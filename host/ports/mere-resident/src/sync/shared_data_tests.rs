use personae::{IdentityProvider, InMemoryProvider};

use super::*;
use crate::sync::document_review::PrivateReview;
use crate::sync::paired_devices::{pair_unpermitted, permit, wait};

const DAY_MS: u64 = 24 * 60 * 60 * 1_000;

async fn write(lane: &PrivateReview, host: &PersonalSyncHost, record: &[u8]) -> Result<(), String> {
    let _alone = lane.serial.lock().await;
    let held = lane.log.operations().await?;
    lane.append(host, &held, record).await.map(drop)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_joined_machine_writes_under_a_permission_the_main_one_gives_and_renews() {
    let temp = tempfile::tempdir().unwrap();
    let identity = InMemoryProvider::from_seed([0x71; 32]);
    let master = identity.master_public_key().to_bytes();
    let (main, joined) = pair_unpermitted(&identity, temp.path()).await;
    let (main_lane, joined_lane) = (temp.path().join("main"), temp.path().join("joined"));
    let at_main = PrivateReview::open(&main_lane, &main.host, &main.keys).await.unwrap();
    let at_joined = PrivateReview::open(&joined_lane, &joined.host, &joined.keys).await.unwrap();

    assert!(joined.host.take_first_permit().await.is_err());
    write(&at_main, &main.host, b"from the main machine").await.unwrap();
    let refused = write(&at_joined, &joined.host, b"too soon").await.unwrap_err();
    assert!(refused.contains("no permission for this machine"), "{refused}");

    let now = now_ms();
    assert_eq!(main.host.give_permits_at(now, 30).await.unwrap(), 2);
    assert_eq!(main.host.give_permits_at(now, 30).await.unwrap(), 0);
    permit(&main.host, &joined.host).await;
    wait("the main machine's edit at the joined one", async || {
        at_joined.log.operations().await.unwrap().len() == 1
    })
    .await;
    write(&at_joined, &joined.host, b"from the joined machine").await.unwrap();
    wait("the joined machine's edit at the main one", async || {
        at_main.log.operations().await.unwrap().len() == 2
    })
    .await;

    let key = at_joined.local.signing_key;
    let place = Place::new(&["mere", "document-review"]).unwrap();
    let edit = |device, at_ms| SignedBy::Machine { key, device, at_ms };
    let (here, there) = (main.host.node_id(), joined.host.node_id());
    let judged = |signed, at| admit(&main.host.writers(), signed, &place, at);
    let dated = edit(there, Some(now));
    assert_eq!(judged(dated, now + 29 * DAY_MS), Ok(master));
    for early in [now + 31 * DAY_MS, now - 2 * DAY_MS] {
        assert!(matches!(judged(dated, early), Err(Refusal::Later(_))));
    }
    let backdated = edit(there, Some(now - 2 * DAY_MS));
    for never in [backdated, edit(there, None), edit(here, Some(now)), SignedBy::Master(master)] {
        assert!(matches!(judged(never, now), Err(Refusal::Never(_))), "{never:?}");
    }

    wait("the two machines connected", async || {
        let peers = main.host.known_peers().await.unwrap();
        peers.iter().any(|peer| peer.connected)
    })
    .await;
    assert_eq!(main.host.give_permits_at(now + 9 * DAY_MS, 30).await.unwrap(), 0);
    assert_eq!(main.host.give_permits_at(now + 11 * DAY_MS, 30).await.unwrap(), 2);
    assert_eq!(judged(dated, now + 40 * DAY_MS), Ok(master));
}

#[test]
fn a_machine_is_given_everything_once_and_then_what_it_had() {
    let (now, lasts) = (1_800_000_000_000, 30 * DAY_MS);
    let first = due(std::iter::empty(), false, now, lasts);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].place, Place::everything());
    assert_eq!(first[0].until_ms, Some(now + lasts));

    let part = |name, until_ms| Reach {
        place: Place::new(&[name]).unwrap(),
        until_ms,
        ..first[0].clone()
    };
    let held = [
        part("turnstone", Some(now + DAY_MS)),
        part("turnstone", Some(now - DAY_MS)),
        part("knot", Some(now + 25 * DAY_MS)),
        part("woodshed", None),
    ];
    let renewed = due(held.iter().cloned(), true, now, lasts);
    assert_eq!(renewed, [part("turnstone", Some(now + lasts))]);
    assert!(due(held.iter().cloned(), false, now, lasts).is_empty(), "not met");
}
