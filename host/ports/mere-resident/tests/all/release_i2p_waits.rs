use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use mere_resident::resident_holder::{
    HeldLogSettings, HolderLaneSettings, I2pRouter, I2pSettings, I2pTimes, WebSettings,
};
use mere_resident::resident_releases::{ReleaseLaneSettings, ReleasePublisher};
use mere_resident::settings::hex32;
use murm_holder::ReplicationStatus;
use murm_resolve::release_alpn;
use personae::{Ed25519Keypair, UnassociatedKeypair};
use release_gateway::HttpListenerPolicyV1;
use transport::i2p::anonymous_i2p_key;
use transport::i2p::fixture::SamFixture;
use transport::i2p_transport::I2pTransport;
use transport::{IrohTransport, Transport};

use super::release_i2p::{
    i2p_only_settings, make_local_release, no_relay_policy, open_client_session, open_i2p_holder,
    push_prepared, wait_holder_reachable,
};
use super::release_i2p_fixes::{Keys, open_dual_holder};
use super::release_web::{custody, page, site};

const PATIENCE: Duration = Duration::from_secs(10);
/// Long enough that nothing seen in a test comes from a second try.
const ONE_ROUND: I2pTimes = I2pTimes {
    connect: Duration::from_millis(800),
    first_retry: Duration::from_secs(120),
    last_retry: Duration::from_secs(120),
};
const GROWING: I2pTimes = I2pTimes {
    connect: Duration::from_millis(500),
    first_retry: Duration::from_secs(1),
    last_retry: Duration::from_secs(4),
};

pub(super) fn dead_ticket() -> String {
    let peer = hex32(&UnassociatedKeypair::generate().public_key().to_bytes());
    let nowhere = anonymous_i2p_key(&UnassociatedKeypair::generate());
    format!("mi2p1.{peer}.{}", nowhere.destination().b32())
}

fn router(root: &Path, fixture: &SamFixture, times: I2pTimes) -> I2pRouter {
    let settings = I2pSettings::external(fixture.bridge().addr());
    I2pRouter::open_timed(root.join("router"), &settings, times).unwrap()
}

pub(super) fn listed(log: &[u8; 32], hints: &[String]) -> HeldLogSettings {
    HeldLogSettings {
        log: hex32(log),
        hints: hints.to_vec(),
        max_editions: 8,
        hold_until_ms: None,
        max_content_bytes: 1024 * 1024,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_dead_i2p_holder_keeps_no_other_log_or_hint_from_being_read() {
    let fixture = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let router = router(temp.path(), &fixture, ONE_ROUND);
    let source_custody = custody(&temp.path().join("source-c"));
    let source_root = temp.path().join("source");
    let probe = i2p_only_settings(&[]);
    let probe = open_i2p_holder(&source_root, &source_custody, probe, Some(router.clone()));
    let probe = probe.await.unwrap();
    let source_ticket = probe.i2p_ticket().unwrap().to_owned();
    probe.close().await.unwrap();

    let (one, one_chain, one_content) = make_local_release(&source_ticket, false).await;
    let (two, two_chain, two_content) = make_local_release(&source_ticket, false).await;
    let source = i2p_only_settings(&[one, two]);
    let source = open_i2p_holder(&source_root, &source_custody, source, Some(router.clone()));
    let source = source.await.unwrap();
    wait_holder_reachable(&source, true, PATIENCE).await;
    for (log, chain, content) in [
        (one, &one_chain, &one_content),
        (two, &two_chain, &two_content),
    ] {
        push_prepared(
            fixture.bridge(),
            &source_ticket,
            log,
            chain,
            content,
            PATIENCE,
        )
        .await;
    }

    let working = format!("i2p:{source_ticket}");
    let dead = || format!("i2p:{}", dead_ticket());
    let settings = HolderLaneSettings {
        iroh: false,
        i2p: true,
        logs: vec![
            listed(&[0x51; 32], &[dead()]),
            listed(&[0x52; 32], std::slice::from_ref(&working)),
            listed(&one, &[dead(), working.clone()]),
            listed(&two, &[working]),
        ],
        web: Some(WebSettings {
            listener: Some(HttpListenerPolicyV1::loopback(0)),
            onion: false,
            i2p: false,
            logs: vec![hex32(&one), hex32(&two)],
            front: None,
        }),
        ..HolderLaneSettings::default()
    };
    let before = fixture.profiles().len();
    let reader_custody = custody(&temp.path().join("reader-c"));
    let reader_root = temp.path().join("reader");
    let reader = open_i2p_holder(
        &reader_root,
        &reader_custody,
        settings,
        Some(router.clone()),
    );
    let reader = reader.await.unwrap();
    let second_hint = page(&reader, &one, PATIENCE, "Still here.").await;
    assert!(
        second_hint.is_some(),
        "the hint after a dead one was not read"
    );
    let next_log = page(&reader, &two, PATIENCE, "Still here.").await;
    assert!(
        next_log.is_some(),
        "the log after a dead holder was not read"
    );
    let made = fixture.profiles().len() - before;
    assert_eq!(made, 2, "one session to receive and one to read are enough");

    reader.close().await.unwrap();
    source.close().await.unwrap();
    router.shutdown().await.unwrap();
}

/// An iroh peer that holds nothing and counts who asks it.
async fn counting_peer() -> (
    Arc<AtomicUsize>,
    String,
    String,
    tokio::task::JoinHandle<()>,
) {
    let peer = IrohTransport::builder_for(&UnassociatedKeypair::generate())
        .loopback()
        .alpns(vec![release_alpn()])
        .bind()
        .await
        .unwrap();
    let ticket = peer.ticket().await.unwrap();
    let hint = format!("peer:{}", hex32(&peer.local_peer_id().to_bytes()));
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = asked.clone();
    let serving = tokio::spawn(async move {
        while let Ok(accepted) = peer.accept(release_alpn()).await {
            counted.fetch_add(1, Ordering::SeqCst);
            drop(accepted);
        }
    });
    (asked, ticket, hint, serving)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn retries_of_a_dead_i2p_hint_slow_down_and_read_no_iroh_log_again() {
    let fixture = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let router = router(temp.path(), &fixture, GROWING);
    let (asked, peer_ticket, peer_hint, peer) = counting_peer().await;

    let settings = HolderLaneSettings {
        iroh: true,
        i2p: true,
        peer_tickets: vec![peer_ticket],
        logs: vec![
            listed(&[0x61; 32], &[peer_hint]),
            listed(&[0x62; 32], &[format!("i2p:{}", dead_ticket())]),
        ],
        ..HolderLaneSettings::default()
    };
    let holder_custody = custody(&temp.path().join("c"));
    let root = temp.path().join("holder");
    let holder = open_dual_holder(&root, &holder_custody, None, settings, Some(router.clone()));
    let holder = holder.await.unwrap();
    // Tries end near 0.5 s, 2 s, 4.5 s and 9 s, and the next one starts near 13 s.
    tokio::time::sleep(Duration::from_secs(12)).await;
    let made = fixture.profiles().len();
    let refreshes = asked.load(Ordering::SeqCst);
    holder.close().await.unwrap();
    peer.abort();
    router.shutdown().await.unwrap();
    assert_eq!(refreshes, 1, "an I2P retry read the iroh log again");
    assert!(
        (4..=5).contains(&made),
        "{made} sessions in 12 s, with one to receive"
    );
}

fn publisher_keys(seed: u8) -> Arc<Keys> {
    Arc::new(Keys {
        pair: Ed25519Keypair::from_seed([seed; 32]),
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_dead_i2p_holder_keeps_no_other_holder_from_the_release() {
    let fixture = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let router = router(temp.path(), &fixture, ONE_ROUND);
    let keys = publisher_keys(0x63);
    let log = keys.pair.public_key().to_bytes();
    let holder_custody = custody(&temp.path().join("c"));
    let settings = i2p_only_settings(&[log]);
    let root = temp.path().join("holder");
    let holder = open_i2p_holder(&root, &holder_custody, settings, Some(router.clone()));
    let holder = holder.await.unwrap();
    wait_holder_reachable(&holder, true, PATIENCE).await;

    let settings = ReleaseLaneSettings {
        holders: vec![dead_ticket(), holder.i2p_ticket().unwrap().to_owned()],
        relay_only: true,
    };
    let root = temp.path().join("publisher");
    let router_too = Some(router.clone());
    let publisher =
        ReleasePublisher::open_with_i2p(root, &settings, no_relay_policy(), keys, router_too);
    let publisher = publisher.await.unwrap();
    let handle = publisher.handle();
    handle.publish(site("Past the dead one.").encode().unwrap());
    let mut told = handle.watch();
    let one_left = |status: &ReplicationStatus| matches!(status, ReplicationStatus::Pending { awaiting } if awaiting.len() == 1);
    let sent = told.wait_for(|status| one_left(&status.replication));
    let sent = tokio::time::timeout(PATIENCE, sent).await.is_ok();
    assert!(sent, "the holder after a dead one never got the release");

    publisher.close().await.unwrap();
    holder.close().await.unwrap();
    router.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn publishing_to_a_dead_i2p_holder_slows_down() {
    let fixture = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let router = router(temp.path(), &fixture, GROWING);
    let settings = ReleaseLaneSettings {
        holders: vec![dead_ticket()],
        relay_only: true,
    };
    let root = temp.path().join("publisher");
    let (keys, router_too) = (publisher_keys(0x64), Some(router.clone()));
    let publisher =
        ReleasePublisher::open_with_i2p(root, &settings, no_relay_policy(), keys, router_too);
    let publisher = publisher.await.unwrap();
    let started = Instant::now();
    publisher
        .handle()
        .publish(site("Nobody home.").encode().unwrap());
    tokio::time::sleep(Duration::from_secs(12)).await;
    let made = fixture.profiles().len();
    let problem = publisher.handle().status().problem;
    publisher.close().await.unwrap();
    router.shutdown().await.unwrap();
    assert!(
        (3..=4).contains(&made),
        "{made} sessions in {:?}",
        started.elapsed()
    );
    assert!(problem.is_some_and(|problem| problem.contains("unreachable")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_lost_router_makes_neither_lane_spin() {
    let temp = tempfile::tempdir().unwrap();
    let storage = temp.path().join("router");
    let router = I2pRouter::open_timed(storage, &I2pSettings::default(), ONE_ROUND).unwrap();
    // Its thread sees this before it starts a router, and ends.
    router.shutdown().await.unwrap();
    let (asked, peer_ticket, peer_hint, peer) = counting_peer().await;
    let settings = HolderLaneSettings {
        iroh: true,
        i2p: true,
        peer_tickets: vec![peer_ticket],
        logs: vec![
            listed(&[0x71; 32], &[peer_hint]),
            listed(&[0x72; 32], &[format!("i2p:{}", dead_ticket())]),
        ],
        ..HolderLaneSettings::default()
    };
    let holder_custody = custody(&temp.path().join("c"));
    let root = temp.path().join("holder");
    let holder = open_dual_holder(&root, &holder_custody, None, settings, Some(router.clone()));
    let holder = holder.await.unwrap();
    let settings = ReleaseLaneSettings {
        holders: vec![dead_ticket()],
        relay_only: true,
    };
    let root = temp.path().join("publisher");
    let (keys, router_too) = (publisher_keys(0x65), Some(router.clone()));
    let publisher =
        ReleasePublisher::open_with_i2p(root, &settings, no_relay_policy(), keys, router_too);
    let publisher = publisher.await.unwrap();
    let handle = publisher.handle();
    handle.publish(site("No router.").encode().unwrap());
    tokio::time::sleep(Duration::from_secs(1)).await;

    let before = asked.load(Ordering::SeqCst);
    let mut told = handle.watch();
    let mut changes = 0;
    let counting = async {
        while told.changed().await.is_ok() {
            changes += 1;
        }
    };
    let _ = tokio::time::timeout(Duration::from_secs(4), counting).await;
    let refreshes = asked.load(Ordering::SeqCst) - before;
    peer.abort();
    publisher.close().await.unwrap();
    holder.close().await.unwrap();
    assert!(
        refreshes <= 1 && changes <= 2,
        "{refreshes} refreshes, {changes} status changes"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_holder_still_answers_after_accepts_that_failed() {
    let fixture = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let router = router(temp.path(), &fixture, GROWING);
    let custody = custody(&temp.path().join("custody"));
    let root = temp.path().join("holder");
    let probe = open_i2p_holder(
        &root,
        &custody,
        i2p_only_settings(&[]),
        Some(router.clone()),
    );
    let probe = probe.await.unwrap();
    let ticket = probe.i2p_ticket().unwrap().to_owned();
    probe.close().await.unwrap();

    let (log, chain, content) = make_local_release(&ticket, false).await;
    let holder = open_i2p_holder(&root, &custody, i2p_only_settings(&[log]), Some(router));
    let holder = holder.await.unwrap();
    wait_holder_reachable(&holder, true, PATIENCE).await;
    fixture.drop_accepted(2);
    let session = open_client_session(fixture.bridge(), PATIENCE).await;
    for _ in 0..2 {
        let dialer = I2pTransport::new(
            session.clone(),
            &UnassociatedKeypair::generate(),
            Vec::new(),
        )
        .with_connect_timeout(PATIENCE);
        let peer = dialer.add_peer_ticket(&ticket).unwrap();
        let dropped = dialer.connect(peer, release_alpn()).await;
        assert!(dropped.is_err(), "the bridge dropped this stream");
    }
    push_prepared(fixture.bridge(), &ticket, log, &chain, &content, PATIENCE).await;
    holder.close().await.unwrap();
    fixture.shutdown().await;
}
