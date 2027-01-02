//! Same resident as the local history tests, driven by personal_meres_fleet.py.
//! The controller only relays enrollment and barriers. The peer discovers
//! all homes, records and links via the private sync services.
use super::*;
use crate::resident_reservoir::common::{Change, LINK_INTENT, LINK_SCHEMA, LinkV1};
use crate::sync::document_history::tests::fleet::{connect, receive, send};
use catchment::{Home, HomeId};
use chirograph::{IntentInvocation, IntentResult};
use sceno::InstanceId;
use graphshell_endpoint::IntentSink;
use pandect::common_graph::{Edge, Kind, Reference};

const SHARED: &str = "Shared study";
const PRIVATE: &str = "Not on the network";
const FIRST: (&str, &str) = ("session", "one");
const SECOND: (&str, &str) = ("response", "two");

async fn gate(name: &'static str) {
    send(name, ());
    assert_eq!(receive::<String>().await, name);
}

async fn home(s: &ResidentReservoir) -> Option<Home> {
    s.homes()
        .await
        .unwrap()
        .into_iter()
        .find(|h| h.name == SHARED)
}

async fn write_link(side: &Side, record: &MereRecord, change: Change) {
    let (mut endpoint, view, reading) = side.projection(record).await;
    let result = endpoint
        .invoke(IntentInvocation {
            session: view.session,
            target: InstanceId(0),
            observed_epoch: view.scene.epoch,
            observed_revision: view.scene.revision,
            intent: LINK_INTENT.into(),
            payload: chirograph::wire::encode(&LinkV1 {
                schema: LINK_SCHEMA.into(),
                observed: reading.stamp().unwrap(),
                change,
            })
            .unwrap(),
        })
        .unwrap();
    assert_eq!(result, IntentResult::Accepted);
}

// The origin can also see the link target in another Mere. The term (and
// hence its node UUID) is deliberately the same on both ends. Do not let
// iteration order choose a home or silently accept an ambiguous session.
fn reference(reading: &Reading, record: &MereRecord) -> Reference {
    let node = ResourceNode::for_term(&format!("{PREFIX}session")).id();
    let mut matching = reading.facts.iter().map(|f| f.reference).filter(|r| {
        r.store == record.id && r.node == node && r.kind == Kind::Resource
    });
    let found = matching.next().expect("source resource in the selected Mere");
    assert!(matching.next().is_none(), "ambiguous source session");
    found
}

async fn populate(side: &Side, name: &str, value: &str) -> (Home, MereRecord, Reference) {
    let home = side
        .resident
        .create_home(name.into(), HomeAccess::default())
        .await
        .unwrap();
    let record = side
        .resident
        .ensure_in(
            &side.routes,
            &AppId::new("woodshed"),
            home.id,
            DomainId::new(OWNED).unwrap(),
        )
        .await
        .unwrap();
    change(&mut side.client(&record).await, &[(FIRST.0, value)]).await;
    let reading = side.facts(&record).await;
    assert_eq!(reading.owners[0].history, History::Local);
    let found = reference(&reading, &record);
    (home, record, found)
}

async fn prepare(side: &Side) -> Reference {
    let (shared, record, source) = populate(side, SHARED, FIRST.1).await;
    let (_, _, target) = populate(side, PRIVATE, "local only").await;
    assert_ne!(source.store, target.store);
    assert_eq!(source.node, target.node);
    write_link(
        side,
        &record,
        Change::Assert {
            source,
            target,
            predicate: Uuid::new_v4(),
        },
    )
    .await;
    let linked = side.facts(&record).await;
    let [Edge::Visible(edge)] = linked.edges.as_slice() else { panic!("missing local link") };
    assert_eq!((edge.source,edge.target),(source,target));
    assert!(linked.facts.iter().any(|f| f.reference == target));
    assert_eq!(reference(&linked, &record), source);
    let mut reversed = linked;
    reversed.facts.reverse();
    assert_eq!(reference(&reversed, &record), source);
    side.resident
        .configure_home(&shared, shared.access.clone(), Replication::Personal)
        .await
        .unwrap();
    source
}

async fn expected(side: &Side, origin: bool) -> MereRecord {
    wait("source home and owner", async || {
        let Some(h) = home(&side.resident).await else {
            return false;
        };
        for r in side.resident.meres().await.unwrap() {
            if h.id.partition(r.persona, &r.domain) == r.id {
                return side.routes.history_mode(&r).await == History::Personal;
            }
        }
        false
    })
    .await;
    let id = home(&side.resident).await.unwrap().id;
    let all = side.resident.meres().await.unwrap();
    assert_eq!(all.len(), if origin { 2 } else { 1 });
    let record = all
        .into_iter()
        .find(|r| id.partition(r.persona, &r.domain) == r.id)
        .unwrap();
    assert_ne!(id, HomeId::personal(record.persona));
    assert_eq!(
        side.resident
            .homes()
            .await
            .unwrap()
            .iter()
            .any(|h| h.name == PRIVATE),
        origin
    );
    record
}

async fn exercise(side: &Side, origin: bool, original: Option<Reference>) -> Reference {
    let record = expected(side, origin).await;
    let mut client = side.client(&record).await;
    until(
        &mut client,
        "local edit before enabling replication",
        |lines| together(lines).unwrap() == Some(kept(&[FIRST])),
    )
    .await;
    wait("link arrived", async || {
        !side.facts(&record).await.edges.is_empty()
    })
    .await;
    let reading = side.facts(&record).await;
    let source = reference(&reading, &record);
    if let Some(before) = original {
        assert_eq!(before, source);
        assert!(matches!(reading.edges.as_slice(), [Edge::Visible(_)]));
    } else {
        assert!(reading.incomplete);
        assert_eq!(reading.edges, vec![Edge::Restricted { source }]);
        assert!(
            reading
                .facts
                .iter()
                .all(|f| f.reference.store == source.store)
        );
    }
    // Compare independently observed references at the controller, not at the peer.
    send("reference", source);
    gate("restricted").await;
    if origin {
        let Edge::Visible(link) = &reading.edges[0] else {
            unreachable!()
        };
        write_link(side, &record, Change::Withdraw { assertion: link.id }).await;
    } else {
        change(&mut client, &[SECOND]).await;
    }
    until(&mut client, "return edit", |lines| {
        together(lines).unwrap() == Some(kept(&[FIRST, SECOND]))
    })
    .await;
    wait("withdrawal", async || {
        side.facts(&record).await.edges.is_empty()
    })
    .await;
    gate("return-edit").await;
    source
}

async fn offline_policy(root: &Path, device: &Device, origin: bool) {
    let local = ResidentReservoir::open(root, device.keys.clone())
        .await
        .unwrap();
    let old = home(&local).await.unwrap();
    let extra = if origin { "hocket" } else { "redshank" };
    let policy = HomeAccess {
        named: Some(["woodshed".to_owned(), extra.to_owned()].into()),
        ..Default::default()
    };
    local
        .configure_home(&old, policy, Replication::Personal)
        .await
        .unwrap();
}

async fn verify_reopen(side: &Side, origin: bool, original: Reference) {
    let record = expected(side, origin).await;
    wait("concurrent policies", async || {
        home(&side.resident).await.unwrap().conflicted()
    })
    .await;
    let h = home(&side.resident).await.unwrap();
    assert!(h.access.allows("woodshed"));
    assert!(!h.access.allows("hocket") && !h.access.allows("redshank"));
    let mut held = side.client(&record).await;
    let lines = held.lines().await.unwrap();
    assert_eq!(together(&lines).unwrap(), Some(kept(&[FIRST, SECOND])));
    let view = side.facts(&record).await;
    assert_eq!(reference(&view, &record), original);
    assert!(view.edges.is_empty());
    gate("narrow-after-restart").await;
    if origin {
        let access = HomeAccess {
            named: Some(["hocket".to_owned()].into()),
            ..Default::default()
        };
        side.resident
            .configure_home(&h, access, Replication::Personal)
            .await
            .unwrap();
    }
    wait("resolved and revoked", async || {
        let current = home(&side.resident).await.unwrap();
        !current.conflicted()
            && !current.access.allows("woodshed")
            && current.access.allows("hocket")
    })
    .await;
    assert!(held.refresh().await.is_err());
    assert!(
        side.catalog
            .update(|c| c.open(&mere_route_id(&record.route_key()), &context("woodshed")))
            .await
            .is_err()
    );
    gate("revoked").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "two physical machines; run host/scripts/personal_meres_fleet.py"]
async fn physical_personal_meres() {
    let origin = match std::env::var("MERE_HISTORY_FLEET_ROLE").as_deref() {
        Ok("origin") => true,
        Ok("sibling") => false,
        _ => panic!("use personal_meres_fleet.py"),
    };
    let tmp = tempfile::tempdir().unwrap();
    let person = personae::InMemoryProvider::from_seed(receive().await);
    let device = connect(origin, &person, tmp.path()).await;
    let root = tmp.path().join("resident");
    let first = Side::start(&root, &device, false).await;
    assert!(first.resident.meres().await.unwrap().is_empty());
    let source = if origin {
        Some(prepare(&first).await)
    } else {
        None
    };
    first.close().await;
    gate("prepared").await;
    let side = Side::start(&root, &device, true).await;
    let observed = exercise(&side, origin, source).await;
    side.close().await;
    gate("detached").await;
    offline_policy(&root, &device, origin).await;
    gate("offline-choices").await;
    let side = Side::start(&root, &device, true).await;
    verify_reopen(&side, origin, observed).await;
    side.close().await;
    device.stop().await;
    send("closed", ());
}
