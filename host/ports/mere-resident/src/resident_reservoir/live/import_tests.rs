//! Two admitted connections to the same resident. Only the trusted desk
//! can initiate a job. The app never supplies an audience or approval.
use super::super::{
    RESIDENT_RESERVOIR_ROUTE, ReservoirEndpoint,
    copies::Desk,
    imports::{Answer, Confirmed, Item, Plan, Reply, Request as Pull, Task},
    mere_client_declaration,
};
use super::*;
use crate::resident_mere::fixture::{context, fixture};
use catchment::{DomainId, HomeAccess, Replication};
use chirograph::{PortableCardV1, ResourceRequest};
use graphshell_endpoint::{IntentSink, PresentationSource, ProjectionSource};
use graphshell_host::endpoint_catalog::ResidentEndpointSession;

fn offer(door: &mut ResidentEndpointSession, r: Pull) -> Result<Reply, String> {
    let snap = door.snapshot(ReservoirEndpoint::request()).unwrap();
    let nonce = Uuid::new_v4();
    let result = door
        .invoke(IntentInvocation {
            session: snap.session,
            target: super::super::RESERVOIR_INSTANCE,
            observed_epoch: snap.scene.epoch,
            observed_revision: snap.scene.revision,
            intent: INTENT.into(),
            payload: chirograph::wire::encode(&Message {
                nonce,
                schema: SCHEMA.into(),
                action: Op::ImportV1(Box::new(r)),
            })
            .unwrap(),
        })
        .unwrap();
    if let IntentResult::Rejected { reason } = result {
        return Err(reason);
    }
    assert_eq!(result, IntentResult::Accepted);
    let now = door.snapshot(ReservoirEndpoint::request()).unwrap();
    for value in now.presentation.offers.values().flatten() {
        let bytes = door
            .resource(ResourceRequest {
                session: now.session.clone(),
                resource: value.resource,
            })
            .unwrap()
            .bytes;
        let card: PortableCardV1 = serde_json::from_slice(&bytes).unwrap();
        for field in card.values {
            if field.label == format!("{SCHEMA}/{nonce}") {
                let Out::ImportV1(out) = serde_json::from_str(&field.value).unwrap() else {
                    panic!()
                };
                return Ok(*out);
            }
        }
    }
    panic!("missing reply")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn native_imports_bind_audience_owner_and_private_version() {
    let f = fixture(0x8199, "divination").await;
    let app = AppId::new("cleromancy");
    let declaration = mere_client_declaration();
    crate::applications::install(
        &f.grants,
        vec![crate::applications::grant_for(&app, &declaration, None)],
    );
    f.grants
        .grant_default(super::super::ResidentReservoir::route());
    let extra = f
        .reservoir
        .create_home("Another".into(), HomeAccess::default())
        .await
        .unwrap();
    f.reservoir
        .ensure_in(
            &f.routes,
            &app,
            extra.id,
            DomainId::new("divination").unwrap(),
        )
        .await
        .unwrap();
    let open = || {
        f.catalog.update(|c| {
            c.open(
                RESIDENT_RESERVOIR_ROUTE,
                &context("cleromancy").with_declaration(declaration.clone()),
            )
        })
    };
    let mut provider = open().await.unwrap();
    let mut other = open().await.unwrap();
    let unreadable = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let changed = unreadable.clone();
    assert!(matches!(
        offer(&mut provider, Pull::Poll).unwrap(),
        Reply::Wait
    ));
    let worker = async {
        let mut installed = 0;
        let mut needs_journal = 2;
        let item = Item {
            key: "source".into(),
            title: "Reading".into(),
        };
        loop {
            let msg = offer(&mut provider, Pull::Poll).unwrap();
            let Reply::Work(id, pair, command) = msg else {
                tokio::time::sleep(Duration::from_millis(5)).await;
                continue;
            };
            assert_eq!(pair.destination.home, extra.id);
            assert_ne!(pair.source, pair.destination);
            assert!(offer(&mut other, Pull::Check(id)).is_err());
            assert!(offer(&mut other, Pull::Reply(id, Err("fake".into()))).is_err());
            assert!(matches!(
                offer(&mut provider, Pull::Check(id)).unwrap(),
                Reply::Ok
            ));
            let result = match command {
                Task::Catalog => Answer::Catalog(vec![item.clone()]),
                Task::Plan(key, selected) => {
                    assert_eq!(key, item.key);
                    let unresolved = needs_journal > 0;
                    if unresolved {
                        needs_journal -= 1;
                        assert!(selected.is_empty());
                    }
                    let option = if unresolved || selected.iter().any(|s| s == "journal") {
                        Item { key: "journal".into(), title: "New journal".into() }
                    } else {
                        Item { key: "note".into(), title: "Reflection".into() }
                    };
                    Answer::Plan(Plan {
                        item: item.clone(),
                        version: "v1".into(),
                        destination: if unresolved { String::new() } else { "empty".into() },
                        required: vec!["Sealed draw".into()],
                        optional: vec![option],
                        selected,
                        source_node: None,
                    })
                },
                Task::InstallIn(..) => panic!("unscoped owner"),
                Task::Install(plan) => {
                    // A search invitation changed after dispatch. An unverifiable
                    // audience must refuse the owner's final write check.
                    changed.store(true, std::sync::atomic::Ordering::SeqCst);
                    assert!(offer(&mut provider, Pull::Check(id)).is_err());
                    changed.store(false, std::sync::atomic::Ordering::SeqCst);
                    assert!(matches!(
                        offer(&mut provider, Pull::Check(id)),
                        Ok(Reply::Ok)
                    ));
                    assert!(plan.selected.is_empty());
                    installed += 1;
                    assert_eq!(installed, 1);
                    Answer::Installed(Confirmed {
                        key: "copy".into(),
                        node: None,
                    })
                },
            };
            assert!(matches!(
                offer(&mut provider, Pull::Reply(id, Ok(result))).unwrap(),
                Reply::Ok
            ));
            assert!(offer(&mut provider, Pull::Check(id)).is_err());
        }
    };
    let review = async {
        let mut d = Desk::default();
        d.watch_readers(move || {
            if unreadable.load(std::sync::atomic::Ordering::SeqCst) {
                return Err("Unknown search audience".into());
            }
            Ok(Default::default())
        });
        macro_rules! ask {
            ($reply:expr) => {
                Box::pin(d.respond(&f.reservoir, &f.routes, $reply)).await
            };
        }
        macro_rules! click {
            ($menu:expr,$idx:expr) => {
                ask!(Some(($menu.token, $idx))).unwrap()
            };
        }
        macro_rules! start {
            () => {{
                let menu = ask!(None).unwrap();
                let i = menu
                    .actions
                    .iter()
                    .position(|v| v.contains("cleromancy → Another"))
                    .unwrap();
                let catalog = click!(menu, i);
                assert!(catalog.text.contains("Replication"));
                let review = click!(catalog, 0);
                assert!(review.text.contains("Sealed draw"));
                review
            }};
        }
        let choices = start!();
        assert_eq!(choices.actions, vec!["Include · New journal"]);
        assert!(ask!(Some((choices.token, 1))).is_err());
        let choices = start!();
        let named = click!(choices, 0);
        assert!(named.actions.iter().any(|a| a.contains("Approve selected")));
        let review = start!();
        assert!(ask!(Some((review.token, 2))).is_err());
        let review = start!();
        let approved = click!(review, 1);
        let different = click!(approved, 0);
        assert!(ask!(Some((different.token, 2))).is_err());
        let review = start!();
        let approved = click!(review, 1);
        let saved = click!(approved, 2);
        assert!(
            saved.text.contains("Private receipt saved"),
            "{}",
            saved.text
        );
        assert!(ask!(Some((approved.token, 2))).is_err());
        d = Desk::default();
        let prior = start!();
        assert!(prior.text.contains("Already copied"));
        let other = click!(prior, 0);
        let approved = click!(other, 1);
        let mut access = extra.access.clone();
        access.denied.insert("cleromancy".into());
        f.reservoir
            .configure_home(&extra, access, Replication::Local)
            .await
            .unwrap();
        assert!(ask!(Some((approved.token, 2))).is_err());
    };
    tokio::select! {
        _=Box::pin(review)=>{},
        _=worker=>unreachable!(),
        _=tokio::time::sleep(Duration::from_secs(20))=>panic!("import stalled"),
    }
}
