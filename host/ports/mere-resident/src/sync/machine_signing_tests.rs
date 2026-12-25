//! A machine signs edits with its own key, and stops counting once it leaves the list.
use catchment::replica::{DomainOperation, Refusal, SignedBy};
use personae::{IdentityProvider, InMemoryProvider};

use super::document_review::PrivateReview;
use super::listed_device::tests::{PASSPHRASE, lockable_custody_for};
use super::paired_devices::{pair, wait};
use super::personal_sync_host::PersonalSyncHost;

async fn append(lane: &PrivateReview, host: &PersonalSyncHost, record: &[u8]) -> DomainOperation {
    let _alone = lane.serial.lock().await;
    let held = lane.log.operations().await.unwrap();
    lane.append(host, &held, record).await.unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_machine_signs_as_itself_until_it_leaves_the_list() {
    let temp = tempfile::tempdir().unwrap();
    let identity = InMemoryProvider::from_seed([0x64; 32]);
    let master = identity.master_public_key().to_bytes();
    let vault = lockable_custody_for(&temp.path().join("b").join("custody"), &identity);
    let (left, right) = pair(&identity, temp.path()).await;
    let (a_path, b_path) = (
        temp.path().join("left-lane"),
        temp.path().join("right-lane"),
    );
    let a = PrivateReview::open(&a_path, &left.host, &left.keys)
        .await
        .unwrap();
    let b = PrivateReview::open(&b_path, &right.host, &right.keys)
        .await
        .unwrap();

    vault.lock_vault().unwrap();
    let refused = b.append(&right.host, &[], b"while locked").await.unwrap_err();
    assert!(refused.contains("the vault is locked"), "{refused}");
    vault.unlock_with_passphrase(PASSPHRASE).unwrap();

    left.host.seals().0.write().unwrap().writers = Default::default();
    let first = append(&b, &right.host, b"while listed").await;
    assert!(
        first.header.extensions.writer.is_none(),
        "no main key took part"
    );
    assert_eq!(*first.header.verifying_key.as_bytes(), b.local.signing_key);
    wait("an edit ahead of its writer's documents", async || {
        a.log.pending_operations().await.unwrap().len() == 1
    })
    .await;
    assert!(a.log.operations().await.unwrap().is_empty());
    left.host.key_paired_devices().await.unwrap();
    wait("the held edit once listed", async || {
        a.log.operations().await.is_ok_and(|held| held.len() == 1)
    })
    .await;
    assert!(a.log.pending_operations().await.unwrap().is_empty());

    let (key, here, there) = (
        b.local.signing_key,
        left.host.node_id(),
        right.host.node_id(),
    );
    let stands_for =
        |host: &PersonalSyncHost, device| {
            let at_ms = Some(super::shared_data::now_ms());
            let place = notochord::permits::Place::everything();
            let signed = SignedBy::Machine { key, device, at_ms };
            host.seals().root_of(signed, &place)
        };
    assert_eq!(stands_for(&left.host, there), Ok(master));
    let borrowed = stands_for(&left.host, here).unwrap_err();
    assert!(
        matches!(borrowed, Refusal::Never(_)),
        "one machine cannot name another"
    );

    let dropped = right.tag();
    a.close().await.unwrap();
    drop(a);
    let left = left.stop().await.without(&identity, &dropped);
    let left = left.restart(&identity, &temp.path().join("a")).await;
    let gone = stands_for(&left.host, there).unwrap_err();
    assert!(matches!(gone, Refusal::Unlisted(_)));

    let a = PrivateReview::open(&a_path, &left.host, &left.keys)
        .await
        .unwrap();
    let late = append(&b, &right.host, b"after the drop").await;
    let refused = a.accept(&late).await.unwrap_err();
    assert!(refused.contains("no device list here"), "{refused}");
    assert!(a.log.pending_operations().await.unwrap().is_empty());
    let held = a.log.operations().await.unwrap();
    assert_eq!(
        held.iter().map(|op| op.hash).collect::<Vec<_>>(),
        [first.hash]
    );
}
