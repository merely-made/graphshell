use super::*;
use crate::coop::{Contact, Owner, TERMS, now_ms, tests::fixture};
use chirograph::{
    ProjectionSession,
    document::{Edition, Part},
};
use personae::{IdentityProvider, InMemoryProvider};

fn select(label: &str, size: usize) -> Selection {
    let mut reading = Reading::new(Edition::new("author", "approved", "v1", "selection"));
    let mut part = Part::new("a", "passage", "Selected").role("passage");
    part.text = Some(label.into());
    reading.push(None, part);
    let mut asset = Part::new("asset", "figure", "Figure").role("figure");
    asset.assets.push("pixel".into());
    reading.push(Some("a"), asset);
    reading.connect("a", "asset", "link");
    Selection {
        credit: "Approved source".into(),
        reading,
        assets: BTreeMap::from([("pixel".into(), vec![123; size])]),
    }
}
fn terms(mode: Mode) -> Terms {
    Terms {
        mode,
        retain: true,
        export: false,
        point: true,
    }
}
fn root(p: &InMemoryProvider) -> Person {
    p.master_public_key().to_bytes()
}
fn peer(p: &InMemoryProvider) -> Person {
    Contact::create(p, &TERMS).unwrap().peer()
}
fn session() -> ProjectionSession {
    ProjectionSession("guest".into())
}

#[test]
fn two_contributors_later_guest_independent_revocations_and_offline_deposit() {
    pollster::block_on(async {
        let store = muniment::MemoryBackend::new();
        let (mut owner, a, b, id) = fixture(store.clone()).await;
        let c = InMemoryProvider::from_seed([13; 32]);
        let d = InMemoryProvider::from_seed([14; 32]);
        let one = select("one", 41);
        let two = select("two", 19);
        for user in [&b, &c] {
            owner
                .invite(
                    &a,
                    Contact::create(user, &TERMS).unwrap(),
                    true,
                    now_ms() + 120000,
                )
                .await
                .unwrap();
            let initial = owner.guest_data(peer(user)).unwrap();
            assert_eq!(initial.parts().unwrap().permissions, Permissions::default());
            owner
                .set_permissions(&a, root(user), Permissions::OWNER)
                .await
                .unwrap();
        }
        assert!(owner.revoke(&a).await.is_err());
        let audience = BTreeSet::from([root(&a), root(&b), root(&c)]);
        let data = owner.guest_data(peer(&b)).unwrap();
        let cancelled = data
            .preview(one.clone(), terms(Mode::Deposit), audience.clone(), None)
            .unwrap();
        drop(cancelled);
        assert!(owner.owner_data().parts().unwrap().items.is_empty());
        let preview = data
            .preview(one.clone(), terms(Mode::Deposit), audience.clone(), None)
            .unwrap();
        let key = preview.publication().key;
        let command = preview.confirm(&data).unwrap();
        owner
            .guest_parts(peer(&b), session(), command.clone())
            .await
            .unwrap();
        owner
            .guest_parts(peer(&b), session(), command.clone())
            .await
            .unwrap();
        assert!(
            owner
                .guest_parts(peer(&c), session(), command.clone())
                .await
                .is_err()
        );
        let data = owner.guest_data(peer(&c)).unwrap();
        let preview = data
            .preview(two.clone(), terms(Mode::Deposit), audience.clone(), None)
            .unwrap();
        let second = preview.publication().key;
        owner
            .guest_parts(peer(&c), session(), preview.confirm(&data).unwrap())
            .await
            .unwrap();
        let data = owner.guest_data(peer(&b)).unwrap();
        let anchor = Anchor {
            key,
            target: Target::part(&one.reading.edition, "a"),
        };
        let other = Anchor {
            key: second,
            target: Target::part(&two.reading.edition, "asset"),
        };
        let link = data
            .part_command(Action::Associate {
                anchors: vec![anchor.clone(), other],
                kind: Relation::Link("compares".into()),
            })
            .unwrap();
        owner.guest_parts(peer(&b), session(), link).await.unwrap();
        let stale = owner.guest_data(peer(&b)).unwrap();
        let draft = stale
            .preview(one.clone(), terms(Mode::Deposit), audience, None)
            .unwrap();
        owner
            .invite(
                &a,
                Contact::create(&d, &TERMS).unwrap(),
                false,
                now_ms() + 120000,
            )
            .await
            .unwrap();
        assert!(
            draft
                .clone()
                .confirm(&owner.guest_data(peer(&b)).unwrap())
                .is_err()
        );
        assert!(
            owner
                .guest_parts(peer(&b), session(), draft.confirm(&stale).unwrap())
                .await
                .is_err()
        );
        assert!(
            owner
                .set_permissions(&a, root(&d), Permissions::OWNER)
                .await
                .is_err()
        );
        owner
            .set_permissions(
                &a,
                root(&d),
                Permissions {
                    point: true,
                    retain: true,
                    export: true,
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        let guest = owner.guest_data(peer(&d)).unwrap();
        assert!(guest.parts().unwrap().items.is_empty());
        let batch = |key| Approval {
            key,
            person: root(&d),
            allow: true,
        };
        let bdata = owner.guest_data(peer(&b)).unwrap();
        let bad = bdata
            .part_command(Action::Approve(vec![batch(key), batch(second)]))
            .unwrap();
        assert!(owner.guest_parts(peer(&b), session(), bad).await.is_err());
        assert!(
            owner
                .guest_data(peer(&d))
                .unwrap()
                .parts()
                .unwrap()
                .items
                .is_empty()
        );
        let good = bdata
            .part_command(Action::Approve(vec![batch(key)]))
            .unwrap();
        owner.guest_parts(peer(&b), session(), good).await.unwrap();
        let guest = owner.guest_data(peer(&d)).unwrap();
        let view = guest.parts().unwrap();
        assert_eq!(view.items.len(), 1);
        assert!(view.associations.is_empty());
        assert!(view.can_retain(key) && view.can_point(key) && !view.can_export(key));
        let point = guest
            .part_command(Action::Point {
                anchor: anchor.clone(),
                expires: now_ms() + 30000,
            })
            .unwrap();
        owner.guest_parts(peer(&d), session(), point).await.unwrap();
        let view = owner.guest_data(peer(&c)).unwrap().parts.unwrap();
        assert_eq!(Attention::default().followed(&view, now_ms()), None);
        let attention = Attention {
            following: Some(root(&d)),
        };
        assert_eq!(attention.followed(&view, now_ms()), Some(&anchor));
        assert_eq!(attention.followed(&view, u64::MAX), None);
        let item = guest.parts().unwrap().item(key).unwrap().clone();
        let mut download = Download::new(session(), &item).unwrap();
        let chunk = owner.part_chunk(root(&d), download.next_request()).unwrap();
        let offline = download.accept(&chunk).unwrap().unwrap();
        assert_eq!(offline, one);
        assert!(offline.resolves(&anchor.target));
        owner.revoke_guest(&a, root(&d)).await.unwrap();
        assert!(owner.part_chunk(root(&d), download.next_request()).is_err());
        assert!(owner.guest_data(peer(&d)).is_err());
        assert!(
            owner
                .guest_data(peer(&b))
                .unwrap()
                .parts()
                .unwrap()
                .points
                .is_empty()
        );
        drop(owner);
        let owner = Owner::open(store, id, root(&a)).await.unwrap();
        assert!(owner.guest_data(peer(&d)).is_err());
        assert_eq!(
            owner
                .guest_data(peer(&c))
                .unwrap()
                .parts()
                .unwrap()
                .items
                .len(),
            2
        );
        let mut offline_reader = Download::new(session(), &item).unwrap();
        let chunk = owner
            .part_chunk(root(&c), offline_reader.next_request())
            .unwrap();
        assert_eq!(offline_reader.accept(&chunk).unwrap(), Some(one));
    })
}

#[test]
fn live_requires_ongoing_connection_and_a_fresh_review() {
    pollster::block_on(async {
        let backend = muniment::MemoryBackend::new();
        let (mut owner, a, b, id) = fixture(backend.clone()).await;
        owner
            .invite(
                &a,
                Contact::create(&b, &TERMS).unwrap(),
                true,
                now_ms() + 120000,
            )
            .await
            .unwrap();
        owner
            .set_permissions(&a, root(&b), Permissions::OWNER)
            .await
            .unwrap();
        let original = select("original", 5);
        let changed = select("undisclosed change", 7);
        let audience = BTreeSet::from([root(&a), root(&b)]);
        let data = owner.guest_data(peer(&b)).unwrap();
        let preview = data
            .preview(original.clone(), terms(Mode::Live), audience.clone(), None)
            .unwrap();
        let key = preview.publication().key;
        owner
            .guest_parts(peer(&b), session(), preview.confirm(&data).unwrap())
            .await
            .unwrap();
        let anchor = Anchor {
            key,
            target: Target::part(&original.reading.edition, "a"),
        };
        let add = || Action::Associate {
            anchors: vec![anchor.clone()],
            kind: Relation::Annotation("my note".into()),
        };
        let note = owner.owner_data().part_command(add()).unwrap();
        let note_id = note.request;
        owner.owner_parts(note).await.unwrap();
        let guest = owner.guest_data(peer(&b)).unwrap();
        let undo = guest.part_command(Action::Undo(note_id)).unwrap();
        assert!(owner.guest_parts(peer(&b), session(), undo).await.is_err());
        owner
            .guest_parts(
                peer(&b),
                session(),
                guest.part_command(Action::Newer(key)).unwrap(),
            )
            .await
            .unwrap();
        let offered = owner.owner_data().parts.unwrap();
        let item = offered.item(key).unwrap();
        assert!(item.available && item.newer);
        let mut fetch = Download::new(session(), item).unwrap();
        let bytes = owner.owner_chunk(fetch.next_request()).unwrap();
        assert_eq!(fetch.accept(&bytes).unwrap().unwrap(), original);
        owner.active.disconnect(root(&b), Some(&session()));
        assert!(owner.owner_chunk(fetch.next_request()).is_err());
        assert!(
            !owner
                .owner_data()
                .parts
                .unwrap()
                .item(key)
                .unwrap()
                .available
        );
        drop(owner);
        let mut owner = Owner::open(backend, id, root(&a)).await.unwrap();
        let data = owner.guest_data(peer(&b)).unwrap();
        assert!(!data.parts().unwrap().item(key).unwrap().available);
        let resume = |s| {
            data.part_command(Action::Resume {
                key,
                selection: Box::new(s),
            })
            .unwrap()
        };
        assert!(
            owner
                .guest_parts(peer(&b), session(), resume(changed.clone()))
                .await
                .is_err()
        );
        owner
            .guest_parts(peer(&b), session(), resume(original))
            .await
            .unwrap();
        let data = owner.guest_data(peer(&b)).unwrap();
        let update = data
            .preview(changed, terms(Mode::Live), audience, Some(key))
            .unwrap();
        let new_key = update.publication().key;
        owner
            .guest_parts(peer(&b), session(), update.confirm(&data).unwrap())
            .await
            .unwrap();
        let view = owner.owner_data().parts.unwrap();
        assert!(view.item(key).is_err() && view.item(new_key).unwrap().available);
        assert!(view.associations.is_empty());
        assert!(owner.owner_chunk(fetch.next_request()).is_err());
    })
}

#[test]
fn wire_reassembles_reviewed_fields_and_rejects_modified_inventory() {
    let mut selection = select("reviewed", 95000);
    let reviewed = digest(&selection).unwrap();
    selection.assets.insert("hidden".into(), vec![1]);
    assert!(selection.validate().is_err());
    selection.assets.remove("hidden");
    let payloads = selection.assets.clone();
    selection.reading.parts[0].label = "private sibling".into();
    assert_ne!(digest(&selection).unwrap(), reviewed);
    assert_eq!(selection.assets, payloads);
    selection.credit.clear();
    assert!(selection.validate().is_err());
    let approved = select("reviewed", 95000);
    let encoded = chirograph::wire::encode(&approved).unwrap();
    assert_eq!(
        chirograph::wire::decode::<Selection>(&encoded).unwrap(),
        approved
    );
    let a = Anchor {
        key: Key {
            item: Uuid::new_v4(),
            revision: Uuid::new_v4(),
        },
        target: Target::part(&approved.reading.edition, "private"),
    };
    assert!(!approved.resolves(&a.target));
    assert_eq!(super::wire_parts::PACKET_BYTES, 32 * 1024);
}

#[path = "carrier_tests.rs"]
mod carrier;
#[test]
fn changed_audience_stops_cached_resources_and_stale_sessions_even_after_reinvite() {
    use crate::coop::Endpoint;
    use crate::lifecycle::AdmittedEndpointContext;
    use chirograph::{IntentInvocation, IntentResult, ResourceRequest, ResumeRequest};
    use graphshell_endpoint::{
        IntentSink, PresentationSource, ProjectionNoticeSource, ProjectionSource,
        ResumableProjectionSource,
    };
    use std::sync::{Arc, Mutex};
    let (mut owner, a, b, id) = pollster::block_on(fixture(muniment::MemoryBackend::new()));
    let contact = Contact::create(&b, &TERMS).unwrap();
    pollster::block_on(owner.invite(&a, contact.clone(), false, now_ms() + 120000)).unwrap();
    let data = owner.owner_data();
    let preview = data
        .preview(
            select("approved", 140000),
            terms(Mode::Deposit),
            BTreeSet::from([root(&a), root(&b)]),
            None,
        )
        .unwrap();
    let key = preview.publication().key;
    pollster::block_on(owner.owner_parts(preview.confirm(&data).unwrap())).unwrap();
    let shared = Arc::new(Mutex::new(owner));
    let mut ep = Endpoint::new(
        shared.clone(),
        AdmittedEndpointContext::new(session(), peer(&b)),
    )
    .unwrap();
    let data = shared.lock().unwrap().guest_data(peer(&b)).unwrap();
    let get = Download::new(session(), data.parts().unwrap().item(key).unwrap()).unwrap();
    let mut req = get.next_request();
    req.length = 128;
    assert!(
        ep.resource_chunk(req.clone()).is_err(),
        "legacy reading cannot request a part"
    );
    let subscribe = IntentInvocation {
        session: session(),
        target: sceno::InstanceId(0),
        observed_epoch: data.epoch,
        observed_revision: data.revision,
        intent: INTENT.into(),
        payload: vec![],
    };
    assert_eq!(ep.invoke(subscribe).unwrap(), IntentResult::Accepted);
    let snapshot = ep.snapshot(ep.request()).unwrap();
    let resource = snapshot.presentation.offers.values().next().unwrap()[0].resource;
    let cached = ResourceRequest {
        session: session(),
        resource,
    };
    let old = ep.resource(cached.clone()).unwrap();
    assert!(String::from_utf8_lossy(&old.bytes).contains("Approved source"));
    assert_eq!(
        ep.resource_chunk(req.clone())
            .unwrap()
            .decode()
            .unwrap()
            .len(),
        128
    );
    let change = shared
        .lock()
        .unwrap()
        .owner_data()
        .part_command(Action::Approve(vec![Approval {
            key,
            person: root(&b),
            allow: false,
        }]))
        .unwrap();
    pollster::block_on(shared.lock().unwrap().owner_parts(change)).unwrap();
    req.offset = 128;
    assert!(ep.poll_notice().unwrap().is_some());
    assert!(ep.resource_chunk(req).is_err());
    assert!(
        ep.resource(cached).is_err(),
        "earlier cached answer retired"
    );
    let resume = ResumeRequest::new(session(), data.epoch, data.revision);
    assert!(ep.resume(resume.clone()).is_ok());
    assert!(
        shared
            .lock()
            .unwrap()
            .guest_data(peer(&b))
            .unwrap()
            .parts()
            .unwrap()
            .items
            .is_empty()
    );
    pollster::block_on(shared.lock().unwrap().revoke_guest(&a, root(&b))).unwrap();
    assert!(ep.resume(resume.clone()).is_err());
    let fresh = pollster::block_on(shared.lock().unwrap().invite(
        &a,
        contact,
        true,
        now_ms() + 120000,
    ))
    .unwrap();
    assert_eq!(*id.as_uuid(), fresh.session);
    assert!(
        ep.resume(resume).is_err(),
        "a new invitation cannot revive an old connection"
    );
}

#[test]
fn v1_restore_does_not_grant_new_rights_or_change_the_signed_invitation() {
    use crate::coop::slot;
    pollster::block_on(async {
        let backend = muniment::MemoryBackend::new();
        let (mut owner, a, b, id) = fixture(backend.clone()).await;
        let invite = owner
            .invite(
                &a,
                Contact::create(&b, &TERMS).unwrap(),
                true,
                now_ms() + 120000,
            )
            .await
            .unwrap();
        let legacy = serde_json::json!({
            "version":1,"owner":root(&a),"graph":id,"epoch":owner.epoch().0,
            "invitation":invite,"revocation":null,
        });
        drop(owner);
        muniment::JsonSlots::new(backend.clone())
            .save(&slot(id), &legacy)
            .await
            .unwrap();
        let mut migrated = Owner::open(backend.clone(), id, root(&a)).await.unwrap();
        let old = migrated.guest_data(peer(&b)).unwrap();
        assert_eq!(old.access, "editor");
        assert_eq!(old.parts().unwrap().permissions, Permissions::default());
        assert!(
            old.preview(
                select("clip", 4),
                terms(Mode::Deposit),
                [root(&a), root(&b)].into(),
                None
            )
            .is_err()
        );
        migrated
            .set_permissions(
                &a,
                root(&b),
                Permissions {
                    point: true,
                    ..Default::default()
                },
            )
            .await
            .unwrap();
        drop(migrated);
        let reopened = Owner::open(backend, id, root(&a)).await.unwrap();
        assert_eq!(reopened.invitation(), Some(&invite));
        let grant = reopened
            .guest_data(peer(&b))
            .unwrap()
            .parts
            .unwrap()
            .permissions;
        assert!(
            grant.point && !grant.retain && !grant.export && !grant.annotate && !grant.contribute
        );
    })
}
