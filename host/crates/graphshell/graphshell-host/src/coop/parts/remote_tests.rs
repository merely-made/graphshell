use super::*;
use crate::coop::{Contact, TERMS, now_ms};
use crate::coop::{Endpoint, tests::fixture};
use crate::lifecycle::AdmittedEndpointContext;
use chirograph::{
    CapabilityProfile, CarrierOutput, CarrierRequest, PresentationCapability, ProjectionSession,
    document::{Edition, Part, Reading, Target},
};
use graphshell_client::RemoteSession;
use graphshell_endpoint::{
    IntentSink, PresentationSource, ProjectionCatalog, ProjectionNoticeSource, ProjectionSource,
    ResumableProjectionSource, dispatch_common,
};
use std::sync::{Arc, Mutex};

pub(in crate::coop) fn pump<Host>(client: &mut RemoteSession, host: &mut Host)
where
    Host: ProjectionCatalog
        + ProjectionNoticeSource<Error = String>
        + ResumableProjectionSource<Error = String>
        + ProjectionSource<Error = String>
        + IntentSink<Error = String>
        + PresentationSource<Error = String>,
{
    for _ in 0..128 {
        let outgoing = client.take_outgoing();
        if outgoing.is_empty() {
            return;
        }
        for item in outgoing {
            let request: CarrierRequest = chirograph::wire::decode(&item).unwrap();
            let mut resume = |host: &mut Host, req| host.resume(req);
            let response = dispatch_common(host, request, &mut resume).unwrap();
            client.on_item(&chirograph::wire::encode(&CarrierOutput::Response(response)).unwrap());
            while let Some(notice) = host.poll_notice().unwrap() {
                client.on_item(&chirograph::wire::encode(&CarrierOutput::Notice(notice)).unwrap());
            }
        }
    }
    panic!("non-terminating exchange")
}

#[test]
fn remote_driver_negotiates_and_consumes_only_the_admitted_inventory() {
    let (mut owner, a, b, _) = pollster::block_on(fixture(muniment::MemoryBackend::new()));
    let contact = Contact::create(&b, &TERMS).unwrap();
    let person = contact.root();
    let context =
        AdmittedEndpointContext::new(ProjectionSession("browser-relay".into()), contact.peer());
    pollster::block_on(owner.invite(&a, contact, true, now_ms() + 100_000)).unwrap();
    pollster::block_on(owner.set_permissions(&a, person, Permissions::OWNER)).unwrap();
    let shared = Arc::new(Mutex::new(owner));
    let mut endpoint = Endpoint::new(shared.clone(), context).unwrap();
    let mut guest = RemoteSession::new(CapabilityProfile::new([
        PresentationCapability::PortableCard,
    ]));
    assert!(guest.negotiate_parts().is_err());
    guest.joined();
    pump(&mut guest, &mut endpoint);
    assert!(guest.part_view().is_none());
    guest.negotiate_parts().unwrap();
    pump(&mut guest, &mut endpoint);
    let mut reading = Reading::new(Edition::new("public", "selection", "one", "v1"));
    let mut text = Part::new("one", "text/plain", "Passage");
    text.text = Some("Approved".into());
    text.assets.push("figure".into());
    reading.push(None, text);
    let body = Selection {
        credit: "Approved credit".into(),
        reading,
        assets: BTreeMap::from([(
            "figure".into(),
            vec![15; chirograph::MAX_RESOURCE_CHUNK_BYTES as usize + 5],
        )]),
    };
    let room = guest
        .part_view()
        .unwrap_or_else(|| panic!("{}", guest.status()));
    assert_eq!(room.parts.actor, person);
    let preview = room
        .preview(
            body.clone(),
            Terms {
                mode: Mode::Deposit,
                point: true,
                retain: true,
                export: false,
            },
            [person, room.parts.owner].into(),
            None,
        )
        .unwrap();
    let key = preview.publication().key;
    let command = preview.confirm(room).unwrap();
    let id = command.request;
    guest.send_parts(command).unwrap();
    assert!(guest.take_part_acknowledgement().is_none());
    pump(&mut guest, &mut endpoint);
    assert_eq!(
        guest.take_part_acknowledgement(),
        Some(id),
        "{}",
        guest.status()
    );
    guest.read_parts(key).unwrap();
    pump(&mut guest, &mut endpoint);
    assert_eq!(guest.take_part_reading(), Some((key, body.clone())));
    let command = guest
        .part_view()
        .unwrap()
        .part_command(Action::Point {
            anchor: Anchor {
                key,
                target: Target::part(&body.reading.edition, "one"),
            },
            expires: now_ms() + 15_000,
        })
        .unwrap();
    guest.send_parts(command).unwrap();
    pump(&mut guest, &mut endpoint);
    assert_eq!(
        shared
            .lock()
            .unwrap()
            .owner_data()
            .parts()
            .unwrap()
            .points
            .len(),
        1
    );
    let command = guest
        .part_view()
        .unwrap()
        .part_command(Action::Authorize { key, export: true })
        .unwrap();
    guest.send_parts(command).unwrap();
    pump(&mut guest, &mut endpoint);
    assert!(guest.take_part_acknowledgement().is_none());
    guest.channel_closed();
    assert!(guest.part_view().is_none());
    assert!(guest.read_parts(key).is_err());
    drop(endpoint);
    assert!(
        shared
            .lock()
            .unwrap()
            .owner_data()
            .parts()
            .unwrap()
            .points
            .is_empty()
    );
}
