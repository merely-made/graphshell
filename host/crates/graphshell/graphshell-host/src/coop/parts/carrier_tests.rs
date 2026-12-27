use super::*;
use crate::coop::network::{Guest, bind_with_relays, card, host};
use std::sync::{Arc, Mutex};

#[test]
fn three_real_carrier_guests_see_only_authorized_selections() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(3)
        .enable_all()
        .build()
        .unwrap();
    let (mut holder, a, b, id) = runtime.block_on(fixture(muniment::MemoryBackend::new()));
    let c = InMemoryProvider::from_seed([61; 32]);
    let d = InMemoryProvider::from_seed([71; 32]);
    let invite =
        |holder: &mut Owner<muniment::MemoryBackend>, user: &InMemoryProvider, editor: bool| {
            runtime
                .block_on(holder.invite(
                    &a,
                    Contact::create(user, &TERMS).unwrap(),
                    editor,
                    now_ms() + 180000,
                ))
                .unwrap()
        };
    let b_grant = invite(&mut holder, &b, true);
    let c_grant = invite(&mut holder, &c, true);
    let full = Permissions::OWNER;
    runtime
        .block_on(holder.set_permissions(&a, root(&b), full))
        .unwrap();
    runtime
        .block_on(holder.set_permissions(&a, root(&c), full))
        .unwrap();
    let shared = Arc::new(Mutex::new(holder));
    let transport = runtime
        .block_on(bind_with_relays(&a, &[], transport::BindIps::LOOPBACK))
        .unwrap();
    let contact = runtime.block_on(card(&a, id, &transport)).unwrap();
    let mut host = host(shared.clone()).unwrap();
    let server = runtime.spawn(async move {
        loop {
            match host.accept_one(&*transport, now_ms).await {
                Ok(Ok(session)) => {
                    tokio::spawn(async move {
                        let _ = session.finished().await;
                    });
                },
                Ok(Err(_)) => {},
                Err(_) => break,
            }
        }
    });
    let mut bob = Guest::connect(&runtime, &b, b_grant, contact.clone()).unwrap();
    let mut carol = Guest::connect(&runtime, &c, c_grant, contact.clone()).unwrap();

    let mut private = select(
        "approved A",
        chirograph::MAX_RESOURCE_CHUNK_BYTES as usize + 100,
    );
    let mut sibling = Part::new("sibling", "passage", "B label NOT DISCLOSED");
    sibling.text = Some("unapproved B".into());
    private.reading.push(None, sibling);
    private.reading.connect("a", "sibling", "crossing link");
    private.reading.parts[0].native_id = Some("personal/path".into());
    private.reading.parts[0]
        .selectors
        .push(chirograph::document::Selector::Text {
            unit: "utf8".into(),
            start: 0,
            end: 8,
            quote: "approved".into(),
            prefix: String::new(),
            suffix: "context B".into(),
        });
    // Scope the two approved endpoints and remap their asset.
    private.reading.parts[1].assets = vec!["asset".into()];
    let reading = private
        .reading
        .scope(
            &BTreeMap::from([("a".into(), "p".into()), ("asset".into(), "media".into())]),
            Edition::new("source", "selection", "approved", "public"),
        )
        .unwrap();
    let public = Selection {
        reading,
        credit: private.credit.clone(),
        assets: BTreeMap::from([("media".into(), private.assets["pixel"].clone())]),
    };
    let data = bob.data.as_ref().unwrap();
    let preview = data
        .preview(
            public.clone(),
            terms(Mode::Deposit),
            BTreeSet::from([root(&a), root(&b), root(&c)]),
            None,
        )
        .unwrap();
    let key = preview.publication().key;
    let command = preview.confirm(data).unwrap();
    bob.parts(command.clone()).unwrap();
    bob.parts(command).unwrap();
    carol.refresh().unwrap();
    let delivered = carol.read_parts(key).unwrap();
    assert_eq!(delivered, public);
    let clean = |s: &Selection| {
        let fields = serde_json::to_string(&s.reading).unwrap();
        s.credit == "Approved source"
            && ![
                "sibling",
                "personal/path",
                "unapproved B",
                "context B",
                "B label",
            ]
            .iter()
            .any(|marker| fields.contains(marker))
    };
    assert!(clean(&delivered));
    let mut broken = delivered.clone();
    broken.reading.parts[0].selectors = private.reading.parts[0].selectors.clone();
    assert_eq!(delivered.assets, broken.assets);
    assert!(!clean(&broken));
    assert!(broken.validate().is_err(), "metadata-only broken control");
    assert!(private.reading.parts[0].native_id.is_some());
    let carol_data = carol.data.as_ref().unwrap();
    let second = carol_data
        .preview(
            select("second contributor", 10),
            terms(Mode::Live),
            BTreeSet::from([root(&a), root(&c), root(&b)]),
            None,
        )
        .unwrap();
    let live_key = second.publication().key;
    carol.parts(second.confirm(carol_data).unwrap()).unwrap();
    bob.refresh().unwrap();
    assert_eq!(
        bob.read_parts(live_key).unwrap().reading.parts[0]
            .text
            .as_deref(),
        Some("second contributor")
    );

    let d_grant = invite(&mut shared.lock().unwrap(), &d, false);
    runtime
        .block_on(shared.lock().unwrap().set_permissions(
            &a,
            root(&d),
            Permissions {
                point: true,
                retain: true,
                export: true,
                ..Default::default()
            },
        ))
        .unwrap();
    let mut dana = Guest::connect(&runtime, &d, d_grant, contact).unwrap();
    assert!(
        dana.data
            .as_ref()
            .unwrap()
            .parts()
            .unwrap()
            .items
            .is_empty()
    );
    assert!(dana.read_parts(key).is_err());
    bob.refresh().unwrap();
    let grant = bob
        .data
        .as_ref()
        .unwrap()
        .part_command(Action::Approve(vec![Approval {
            key,
            person: root(&d),
            allow: true,
        }]))
        .unwrap();
    bob.parts(grant).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while dana
        .data
        .as_ref()
        .unwrap()
        .parts()
        .unwrap()
        .items
        .is_empty()
        && std::time::Instant::now() < deadline
    {
        dana.poll().unwrap();
    }
    let dana_data = dana.data.as_ref().unwrap();
    assert_eq!(dana_data.parts().unwrap().items.len(), 1);
    assert!(dana_data.parts().unwrap().item(live_key).is_err());
    let export = dana_data
        .part_command(Action::Authorize { key, export: true })
        .unwrap();
    let retain = dana_data
        .part_command(Action::Authorize { key, export: false })
        .unwrap();
    let point = dana_data
        .part_command(Action::Point {
            anchor: Anchor {
                key,
                target: Target::part(&delivered.reading.edition, "p"),
            },
            expires: now_ms() + 20000,
        })
        .unwrap();
    assert!(dana.parts(export).is_err());
    dana.parts(retain).unwrap();
    dana.parts(point).unwrap();
    carol.refresh().unwrap();
    assert_eq!(
        carol.data.as_ref().unwrap().parts().unwrap().points[0].actor,
        root(&d)
    );
    assert_eq!(dana.read_parts(key).unwrap(), delivered);
    runtime
        .block_on(shared.lock().unwrap().revoke_guest(&a, root(&d)))
        .unwrap();
    assert!(dana.refresh().is_err());
    assert!(dana.data.is_none());
    carol.refresh().unwrap();
    assert!(
        carol
            .data
            .as_ref()
            .unwrap()
            .parts()
            .unwrap()
            .points
            .is_empty()
    );
    assert_eq!(carol.read_parts(key).unwrap(), public);
    server.abort();
}
