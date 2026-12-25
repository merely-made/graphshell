use chirograph::{CapabilityProfile, CarrierOutput, CarrierRequest, PresentationCapability};
use graphshell_client::RemoteSession;
use graphshell_endpoint::{ProjectionNoticeSource, ResumableProjectionSource, dispatch_common};
use graphshell_host::live_endpoint::{
    ADMITTED_INTENT, COLOURED_INTENT, LiveEndpoint, REFUSED_INTENT,
};

fn profile() -> CapabilityProfile {
    CapabilityProfile::new([
        PresentationCapability::PortableCard,
        PresentationCapability::Image,
        PresentationCapability::NativeGlyph,
    ])
}

struct Host {
    endpoint: LiveEndpoint,
    verbs: Vec<String>,
}

impl Host {
    fn answer(&mut self, item: &[u8]) -> Vec<Vec<u8>> {
        let request: CarrierRequest = chirograph::wire::decode(item).expect("a request");
        let verb = format!("{:?}", request.body);
        self.verbs
            .push(verb.split(|c: char| !c.is_alphanumeric()).next().unwrap_or_default().to_string());
        let mut resume = |endpoint: &mut LiveEndpoint, request| {
            ResumableProjectionSource::resume(endpoint, request).map_err(|error| error.to_string())
        };
        let response = dispatch_common(&mut self.endpoint, request, &mut resume)
            .expect("only common verbs are asked");
        let mut items = vec![chirograph::wire::encode(&CarrierOutput::Response(response)).unwrap()];
        while let Some(notice) = self.endpoint.poll_notice().unwrap() {
            items.push(chirograph::wire::encode(&CarrierOutput::Notice(notice)).unwrap());
        }
        items
    }

    fn count(&self, verb: &str) -> usize {
        self.verbs.iter().filter(|asked| *asked == verb).count()
    }
}

fn pump(remote: &mut RemoteSession, host: &mut Host) {
    for _ in 0..64 {
        let outgoing = remote.take_outgoing();
        if outgoing.is_empty() {
            return;
        }
        for item in outgoing {
            for answer in host.answer(&item) {
                remote.on_item(&answer);
            }
        }
    }
    panic!("the session never went quiet");
}

fn intent(remote: &RemoteSession, name: &str) -> usize {
    remote
        .actions()
        .iter()
        .position(|(_, action)| action.intent.0 == name)
        .unwrap_or_else(|| panic!("{name} is advertised"))
}

fn cards(remote: &RemoteSession) -> usize {
    remote
        .mounted()
        .map_or(0, |mounted| mounted.scene.tables.items.len())
}

#[test]
fn the_live_board_receipts_hold_without_a_browser() {
    let mut host = Host {
        endpoint: LiveEndpoint::new(),
        verbs: Vec::new(),
    };
    let mut remote = RemoteSession::new(profile());
    remote.joined();
    pump(&mut remote, &mut host);
    assert_eq!(remote.status(), "open");
    assert_eq!(remote.revision(), Some(1));
    assert_eq!(cards(&remote), 1);
    let labels: Vec<String> = remote
        .actions()
        .into_iter()
        .map(|(_, action)| action.label)
        .collect();
    assert!(
        labels.iter().any(|label| label == "Append a card"),
        "{labels:?}"
    );
    assert!(
        labels.iter().any(|label| label == "Forbidden action"),
        "{labels:?}"
    );

    remote.invoke_action(intent(&remote, REFUSED_INTENT));
    pump(&mut remote, &mut host);
    assert!(
        remote.form.status.starts_with("Rejected"),
        "{}",
        remote.form.status
    );
    assert_eq!(remote.revision(), Some(1));
    assert_eq!(host.count("Snapshot"), 2);

    remote.invoke_action(intent(&remote, ADMITTED_INTENT));
    pump(&mut remote, &mut host);
    assert!(
        remote.form.status.starts_with("Accepted"),
        "{}",
        remote.form.status
    );
    assert_eq!(remote.revision(), Some(2));
    assert_eq!(cards(&remote), 2);
    assert_eq!(remote.last_resume(), "updated · 1 → 2");
    let events = remote.take_events();
    assert!(
        events.contains(&"remote-bell revision 2".to_string()),
        "{events:?}"
    );
    assert!(!remote.in_flight());

    remote.disconnect();
    remote.channel_closed();
    assert_eq!(remote.status(), "disconnected");
    host.endpoint.append();
    remote.reconnecting();
    remote.rejoined();
    pump(&mut remote, &mut host);
    assert_eq!(remote.status(), "open");
    assert_eq!(remote.rejoins(), 1);
    assert_eq!(remote.revision(), Some(3));
    assert_eq!(cards(&remote), 3);
    assert_eq!(remote.last_resume(), "updated · 2 → 3");
    assert_eq!(
        host.count("Snapshot"),
        2,
        "the mount was kept: no re-snapshot"
    );
    let events = remote.take_events();
    assert!(
        events.contains(&"remote-rejoined".to_string()),
        "{events:?}"
    );
    assert!(
        events.contains(&"remote-bell revision 3".to_string()),
        "{events:?}"
    );
    assert!(!remote.in_flight());
}

#[test]
fn the_coloured_intent_proves_the_draft_form() {
    let mut host = Host {
        endpoint: LiveEndpoint::new(),
        verbs: Vec::new(),
    };
    let mut remote = RemoteSession::new(profile());
    remote.joined();
    pump(&mut remote, &mut host);
    let labels: Vec<String> = remote
        .actions()
        .into_iter()
        .map(|(_, action)| action.label)
        .collect();
    assert_eq!(
        labels,
        [
            "Append a card",
            "Forbidden action",
            "Append a coloured card"
        ],
        "the bounded intent comes last"
    );

    remote.invoke_action(intent(&remote, COLOURED_INTENT));
    assert!(remote.take_outgoing().is_empty());
    assert_eq!(remote.form.status, "Choose values · Append a coloured card");

    remote.submit_draft();
    assert!(remote.take_outgoing().is_empty());
    assert!(
        remote.form.status.starts_with("Choose required values"),
        "{}",
        remote.form.status
    );
    assert_eq!(remote.status(), "open");

    remote.form.choose("colour", "blue");
    remote.submit_draft();
    pump(&mut remote, &mut host);
    assert!(
        remote.form.status.starts_with("Accepted"),
        "{}",
        remote.form.status
    );
    assert_eq!(remote.revision(), Some(2));
    assert_eq!(cards(&remote), 2);
    assert_eq!(
        remote.card_labels(),
        vec!["Card 1 · Blue".to_string(), "Card 0".to_string()],
        "an appended card leads, as the fixture orders it"
    );
    assert!(remote.form.draft.is_none());
}
