use std::sync::Arc;
use std::time::Duration;

use dramatis_resident::custody_host::{CustodyPersonas, ResidentDeviceKeys};
use mere_resident::resident_holder::{
    HeldLogSettings, HolderLane, HolderLaneSettings, I2pRouter, I2pSettings, WebSettings,
};
use mere_resident::resident_releases::{ReleaseKeys, ReleaseLaneSettings, ReleasePublisher};
use mere_resident::settings::hex32;
use murm_holder::ReplicationStatus;
use murm_resolve::release_alpn;
use murm_sync::IrohOverlay;
use personae::{Ed25519Keypair, UnassociatedKeypair};
use release_gateway::HttpListenerPolicyV1;
use stickleback::edition::edition_topic;
use transport::i2p::fixture::SamFixture;
use transport::{IrohTransport, Transport};

use super::release_i2p::{
    i2p_only_settings, make_local_release, no_relay_policy, open_i2p_holder, push_prepared,
    resolve_over_i2p, wait_holder_reachable,
};
use super::release_web::{
    Custody, Publisher as IrohPublisher, custody, open_holder, page, policy, relay, site,
};

pub(super) struct Keys {
    pub pair: Ed25519Keypair,
}

impl ReleaseKeys for Keys {
    fn create(&self) -> Result<[u8; 32], String> {
        Ok(self.pair.public_key().to_bytes())
    }

    fn sign(&self, _log: [u8; 32], message: &[u8]) -> Result<[u8; 64], String> {
        Ok(self.pair.sign(message).to_bytes())
    }
}

pub(super) async fn open_dual_holder(
    root: &std::path::Path,
    (host, wallet): &Custody,
    relay_url: Option<&transport::RelayUrl>,
    settings: HolderLaneSettings,
    router: Option<I2pRouter>,
) -> Result<mere_resident::resident_holder::ResidentHolder, String> {
    let personas = Arc::new(CustodyPersonas {
        custody: host.clone(),
        wallet_root: wallet.clone(),
    });
    let keys = ResidentDeviceKeys::new(host.clone(), wallet.clone(), host.device_label());
    let host_policy = match relay_url {
        Some(url) => policy(url),
        None => no_relay_policy(),
    };
    match HolderLane::open_with_i2p(root, Some(&settings), host_policy, personas, &keys, router)
        .await
    {
        HolderLane::Open(holder) => Ok(holder),
        HolderLane::Unavailable(reason) => Err(reason),
        HolderLane::Off => panic!("holder off"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fix1_stopped_i2p_does_not_block_iroh_refresh_iroh_publish_or_signing() {
    let (_relay_server, relay_url) = relay().await;
    let fixture = SamFixture::start().await;
    let sam_addr = fixture.bridge().addr();
    let temp = tempfile::tempdir().unwrap();

    // Mint a real I2P holder ticket first, then stop the SAM router.
    let i2p_holder_custody = custody(&temp.path().join("i2p-holder-c"));
    let i2p_holder_root = temp.path().join("i2p-holder");
    let router = I2pRouter::open(
        temp.path().join("router"),
        &I2pSettings::external(sam_addr),
    )
    .unwrap();
    let initial = open_i2p_holder(
        &i2p_holder_root,
        &i2p_holder_custody,
        i2p_only_settings(&[]),
        Some(router.clone()),
    )
    .await
    .unwrap();
    let i2p_ticket = initial.i2p_ticket().unwrap().to_owned();
    initial.close().await.unwrap();
    fixture.shutdown().await;

    // 1a. Refresh: Log 1 has an i2p: hint with the router down; Log 2 has an iroh hint.
    let refresh_custody = custody(&temp.path().join("refresh-c"));
    let refresh_root = temp.path().join("refresh-holder");
    tokio::task::LocalSet::new()
        .run_until(async {
            let iroh_pub = IrohPublisher::start(&relay_url, false).await;
            let stalled_i2p_log = [0x44; 32];
            let settings = HolderLaneSettings {
                iroh: true,
                i2p: true,
                relay_only: true,
                peer_tickets: vec![iroh_pub.ticket.clone()],
                logs: vec![
                    HeldLogSettings {
                        log: hex32(&stalled_i2p_log),
                        hints: vec![format!("i2p:{i2p_ticket}")],
                        max_editions: 8,
                        hold_until_ms: None,
                        max_content_bytes: 1024 * 1024,
                    },
                    HeldLogSettings {
                        log: hex32(&iroh_pub.log),
                        hints: vec![iroh_pub.hint.clone()],
                        max_editions: 8,
                        hold_until_ms: None,
                        max_content_bytes: 1024 * 1024,
                    },
                ],
                web: Some(WebSettings {
                    listener: Some(HttpListenerPolicyV1::loopback(0)),
                    onion: false,
                    i2p: false,
                    logs: vec![hex32(&iroh_pub.log)],
                    front: None,
                }),
                ..HolderLaneSettings::default()
            };
            let holder = open_dual_holder(
                &refresh_root,
                &refresh_custody,
                Some(&relay_url),
                settings,
                Some(router.clone()),
            )
            .await
            .unwrap();
            let refreshed = page(&holder, &iroh_pub.log, Duration::from_secs(10), "Still here.").await;
            assert!(
                refreshed.is_some(),
                "a down I2P router blocked refreshing the second log over iroh"
            );
            assert_eq!(
                holder.i2p_status().and_then(|s| s.refresh).as_deref(),
                Some("waiting for I2P"),
                "holder I2P status must report waiting for I2P"
            );
            iroh_pub.serving.abort();
            holder.close().await.unwrap();
        })
        .await;

    // 1b. Publishing: I2P holder listed BEFORE iroh holder while I2P router is down.
    let pub_keys = Arc::new(Keys {
        pair: Ed25519Keypair::from_seed([0x61; 32]),
    });
    let pub_log = pub_keys.pair.public_key().to_bytes();
    let iroh_holder_custody = custody(&temp.path().join("iroh-holder-c"));
    let iroh_holder_root = temp.path().join("iroh-holder");
    let iroh_holder_settings = HolderLaneSettings {
        iroh: true,
        i2p: false,
        relay_only: true,
        logs: vec![HeldLogSettings {
            log: hex32(&pub_log),
            hints: Vec::new(),
            max_editions: 8,
            hold_until_ms: None,
            max_content_bytes: 1024 * 1024,
        }],
        web: Some(WebSettings {
            listener: Some(HttpListenerPolicyV1::loopback(0)),
            onion: false,
            i2p: false,
            logs: vec![hex32(&pub_log)],
            front: None,
        }),
        ..HolderLaneSettings::default()
    };
    let iroh_holder = open_holder(
        &iroh_holder_root,
        &iroh_holder_custody,
        &relay_url,
        iroh_holder_settings,
    )
    .await
    .unwrap();
    let iroh_ticket = iroh_holder.ticket().to_owned();

    let pub_settings = ReleaseLaneSettings {
        holders: vec![i2p_ticket.clone(), iroh_ticket],
        relay_only: true,
    };
    let publisher = ReleasePublisher::open_with_i2p(
        temp.path().join("publisher"),
        &pub_settings,
        policy(&relay_url),
        pub_keys,
        Some(router.clone()),
    )
    .await
    .unwrap();
    let handle = publisher.handle();
    handle.publish(site("First while I2P down.").encode().unwrap());

    let shown_on_iroh =
        page(&iroh_holder, &pub_log, Duration::from_secs(10), "First while I2P down.").await;
    assert!(
        shown_on_iroh.is_some(),
        "iroh holder listed after a down I2P holder did not receive the release"
    );

    let mut watch = handle.watch();
    tokio::time::timeout(
        Duration::from_secs(5),
        watch.wait_for(|s| {
            s.problem
                .as_deref()
                .is_some_and(|p| p.contains("waiting for I2P"))
        }),
    )
    .await
    .expect("release status never reported waiting for I2P")
    .unwrap();

    // New version published while I2P is down must be signed at once.
    handle.publish(site("Second while I2P down.").encode().unwrap());
    tokio::time::timeout(
        Duration::from_secs(5),
        watch.wait_for(|s| s.sequence == Some(1)),
    )
    .await
    .expect("second version was not signed at once while I2P was down")
    .unwrap();

    // Bring I2P router and I2P holder back; version 2 must replicate to I2P holder.
    let restarted = SamFixture::start_at(sam_addr).await.unwrap();
    let i2p_holder = open_i2p_holder(
        &i2p_holder_root,
        &i2p_holder_custody,
        i2p_only_settings(&[pub_log]),
        Some(router.clone()),
    )
    .await
    .unwrap();
    wait_holder_reachable(&i2p_holder, true, Duration::from_secs(10)).await;

    tokio::time::timeout(
        Duration::from_secs(20),
        watch.wait_for(|s| s.sequence == Some(1) && s.replication == ReplicationStatus::Replicated),
    )
    .await
    .expect("version signed while I2P was down never reached the I2P holder on recovery")
    .unwrap();

    let fetched = resolve_over_i2p(
        restarted.bridge(),
        &i2p_ticket,
        pub_log,
        Duration::from_secs(10),
    )
    .await;
    assert_eq!(fetched, site("Second while I2P down.").encode().unwrap());

    publisher.close().await.unwrap();
    i2p_holder.close().await.unwrap();
    iroh_holder.close().await.unwrap();
    router.shutdown().await.unwrap();
    restarted.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fix2_i2p_hint_with_i2p_off_opens_no_router_and_refreshes_over_iroh() {
    let (_relay_server, relay_url) = relay().await;
    let temp = tempfile::tempdir().unwrap();
    let holder_custody = custody(temp.path());
    let holder_root = temp.path().join("data");

    tokio::task::LocalSet::new()
        .run_until(async {
            let iroh_pub = IrohPublisher::start(&relay_url, false).await;
            let pasted_i2p = format!("i2p:mi2p1.{}.{}.b32.i2p", "a".repeat(64), "b".repeat(52));
            let settings = HolderLaneSettings {
                iroh: true,
                i2p: false,
                relay_only: true,
                peer_tickets: vec![iroh_pub.ticket.clone()],
                logs: vec![HeldLogSettings {
                    log: hex32(&iroh_pub.log),
                    hints: vec![pasted_i2p, iroh_pub.hint.clone()],
                    max_editions: 8,
                    hold_until_ms: None,
                    max_content_bytes: 1024 * 1024,
                }],
                web: Some(WebSettings {
                    listener: Some(HttpListenerPolicyV1::loopback(0)),
                    onion: false,
                    i2p: false,
                    logs: vec![hex32(&iroh_pub.log)],
                    front: None,
                }),
                ..HolderLaneSettings::default()
            };
            let holder = open_holder(&holder_root, &holder_custody, &relay_url, settings)
                .await
                .unwrap();
            assert!(
                holder.i2p_status().is_none(),
                "an i2p: hint with i2p=false must not open an I2P router"
            );
            assert!(
                page(&holder, &iroh_pub.log, Duration::from_secs(15), "Still here.")
                    .await
                    .is_some()
            );
            assert!(
                holder
                    .status_note()
                    .is_some_and(|note| note.contains("i2p")),
                "holder status must note skipped i2p: hints once"
            );
            iroh_pub.serving.abort();
            holder.close().await.unwrap();
        })
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn fix3_dual_carrier_holder_keeps_i2p_logs_out_of_iroh_topics() {
    let fixture = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let holder_custody = custody(temp.path());
    let holder_root = temp.path().join("holder");
    let router = I2pRouter::open(
        temp.path().join("router"),
        &I2pSettings::external(fixture.bridge().addr()),
    )
    .unwrap();

    let probe = open_i2p_holder(
        &holder_root,
        &holder_custody,
        i2p_only_settings(&[]),
        Some(router.clone()),
    )
    .await
    .unwrap();
    let i2p_ticket = probe.i2p_ticket().unwrap().to_owned();
    probe.close().await.unwrap();

    let iroh_log = [0x11; 32];
    let i2p_hinted_log = [0x22; 32];
    let (i2p_pushed_log, chain, content) = make_local_release(&i2p_ticket, false).await;
    let iroh_peer_hex = hex32(&UnassociatedKeypair::generate().public_key().to_bytes());

    let dual = HolderLaneSettings {
        iroh: true,
        i2p: true,
        relay_only: false,
        logs: vec![
            HeldLogSettings {
                log: hex32(&iroh_log),
                hints: vec![format!("peer:{iroh_peer_hex}")],
                max_editions: 8,
                hold_until_ms: None,
                max_content_bytes: 1024 * 1024,
            },
            HeldLogSettings {
                log: hex32(&i2p_pushed_log),
                hints: Vec::new(),
                max_editions: 8,
                hold_until_ms: None,
                max_content_bytes: 1024 * 1024,
            },
            HeldLogSettings {
                log: hex32(&i2p_hinted_log),
                hints: vec![format!("i2p:{i2p_ticket}")],
                max_editions: 8,
                hold_until_ms: None,
                max_content_bytes: 1024 * 1024,
            },
        ],
        ..HolderLaneSettings::default()
    };
    let holder = open_dual_holder(&holder_root, &holder_custody, None, dual, Some(router.clone()))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if holder
                .i2p_status()
                .and_then(|s| s.receiving)
                .is_some_and(|r| r.reachable)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .unwrap();

    push_prepared(
        fixture.bridge(),
        &i2p_ticket,
        i2p_pushed_log,
        &chain,
        &content,
        Duration::from_secs(10),
    )
    .await;

    let carrier = IrohTransport::builder_for(&UnassociatedKeypair::generate())
        .loopback()
        .alpns(vec![release_alpn()])
        .bind()
        .await
        .unwrap();
    let observer = IrohOverlay::builder()
        .discovery()
        .mount(Arc::new(carrier))
        .await
        .unwrap();
    let iroh_topic = *edition_topic(&iroh_log).as_bytes();
    let i2p_pushed_topic = *edition_topic(&i2p_pushed_log).as_bytes();
    let i2p_hinted_topic = *edition_topic(&i2p_hinted_log).as_bytes();
    observer
        .set_topics(
            observer.local_peer_id(),
            &[iroh_topic, i2p_pushed_topic, i2p_hinted_topic],
        )
        .await
        .unwrap();
    let holder_peer = observer.add_peer_ticket(holder.ticket()).await.unwrap();

    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let peers = observer.peers_for_topic(iroh_topic).await.unwrap();
            if peers.iter().any(|known| known.peer == holder_peer) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("iroh log topic was never announced on iroh");

    let pushed_peers = observer.peers_for_topic(i2p_pushed_topic).await.unwrap();
    assert!(
        pushed_peers.is_empty(),
        "log received over I2P leaked into iroh topics: {pushed_peers:?}"
    );
    let hinted_peers = observer.peers_for_topic(i2p_hinted_topic).await.unwrap();
    assert!(
        hinted_peers.is_empty(),
        "log hinted over I2P only leaked into iroh topics: {hinted_peers:?}"
    );

    holder.close().await.unwrap();
    router.shutdown().await.unwrap();
    fixture.shutdown().await;
}
