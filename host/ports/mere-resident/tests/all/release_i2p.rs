use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use dramatis_resident::custody_host::{CustodyPersonas, ResidentDeviceKeys};
use mere_resident::resident_holder::{
    HeldLogSettings, HolderLane, HolderLaneSettings, I2pRouter, I2pRouterStateV1, I2pSettings,
    ResidentHolder, WebSettings,
};
use mere_resident::settings::hex32;
use muniment::MemoryBackend;
use murm_holder::{ReplicationStatus, TransportDialer, push, push_content, request_acks};
use murm_resolve::{Hint, Holder, LogAddress, Resolver, i2p_adapter};
use murm_sync::overlay::HostPolicy;
use personae::{Ed25519Keypair, UnassociatedKeypair};
use stickleback::edition::{
    ContentRef, EditionBody, EditionChain, EditionId, EditionKind, EditionWriter, Provenance,
    SigningKey,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use transport::content::HeldContent;
use transport::i2p::fixture::SamFixture;
use transport::i2p::{Bridge, I2pAddress, I2pSession, Key, TunnelProfile};
use transport::i2p_transport::I2pTransport;
use transport::{BindIps, PeerAddr};

use super::release_web::{Custody, custody, site};

pub(super) fn no_relay_policy() -> HostPolicy {
    HostPolicy {
        mdns: None,
        relay_urls: Vec::new(),
        bind: BindIps::LOOPBACK,
    }
}

pub(super) fn i2p_only_settings(logs: &[[u8; 32]]) -> HolderLaneSettings {
    let hex_logs: Vec<_> = logs.iter().map(hex32).collect();
    HolderLaneSettings {
        iroh: false,
        i2p: true,
        relay_only: false,
        logs: hex_logs
            .iter()
            .map(|log| HeldLogSettings {
                log: log.clone(),
                hints: Vec::new(),
                max_editions: 8,
                hold_until_ms: None,
                max_content_bytes: 1024 * 1024,
            })
            .collect(),
        web: Some(WebSettings {
            listener: None,
            onion: false,
            i2p: true,
            logs: hex_logs,
            front: None,
        }),
        ..HolderLaneSettings::default()
    }
}

pub(super) async fn open_i2p_holder(
    root: &Path,
    (host, wallet): &Custody,
    settings: HolderLaneSettings,
    router: Option<I2pRouter>,
) -> Result<ResidentHolder, String> {
    let personas = Arc::new(CustodyPersonas {
        custody: host.clone(),
        wallet_root: wallet.clone(),
    });
    let keys = ResidentDeviceKeys::new(host.clone(), wallet.clone(), host.device_label());
    match HolderLane::open_with_i2p(
        root,
        Some(&settings),
        no_relay_policy(),
        personas,
        &keys,
        router,
    )
    .await
    {
        HolderLane::Open(holder) => Ok(holder),
        HolderLane::Unavailable(reason) => Err(reason),
        HolderLane::Off => panic!("holder off"),
    }
}

pub(super) async fn wait_holder_reachable(
    holder: &ResidentHolder,
    expected: bool,
    patience: Duration,
) {
    tokio::time::timeout(patience, async {
        loop {
            if let Some(status) = holder.i2p_status() {
                let recv_ok = status
                    .receiving
                    .as_ref()
                    .is_some_and(|e| e.reachable == expected);
                let web_ok = status.web.as_ref().is_some_and(|e| e.reachable == expected);
                let backing_off = matches!(status.router, I2pRouterStateV1::BackingOff { .. });
                if expected && recv_ok && web_ok {
                    return;
                }
                if !expected && recv_ok && web_ok && backing_off {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("holder I2P reachability transition timed out");
}

pub(super) async fn open_client_session(bridge: Bridge, timeout: Duration) -> I2pSession {
    let limit = timeout.min(Duration::from_secs(300));
    tokio::time::timeout(timeout, async {
        loop {
            let made = I2pSession::create(
                bridge,
                Key::Transient,
                TunnelProfile::new(2, 2, 2, false).unwrap(),
                limit,
            )
            .await;
            match made {
                Ok(session) => return session,
                Err(_) => tokio::time::sleep(Duration::from_secs(2)).await,
            }
        }
    })
    .await
    .expect("timed out opening I2P client session")
}

pub(super) async fn fetch_http_over_i2p(
    session: &I2pSession,
    b32: &str,
    path: &str,
    patience: Duration,
) -> String {
    let address = I2pAddress::parse(b32).unwrap();
    tokio::time::timeout(patience, async {
        loop {
            if let Ok(mut stream) = session.connect(&address).await {
                let ask = format!("GET {path} HTTP/1.1\r\nhost: {b32}\r\nconnection: close\r\n\r\n");
                if stream.write_all(ask.as_bytes()).await.is_ok()
                    && stream.flush().await.is_ok()
                {
                    let mut raw = Vec::new();
                    let _ = stream.read_to_end(&mut raw).await;
                    if let Ok(text) = String::from_utf8(raw)
                        && !text.is_empty()
                    {
                        return text;
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    })
    .await
    .expect("HTTP response over I2P")
}

pub(super) async fn resolve_over_i2p(
    bridge: Bridge,
    ticket: &str,
    log: [u8; 32],
    timeout: Duration,
) -> Vec<u8> {
    let session = open_client_session(bridge, timeout).await;
    let transport = I2pTransport::new(session, &UnassociatedKeypair::generate(), Vec::new())
        .with_connect_timeout(timeout);
    let noise = Ed25519Keypair::from_seed(UnassociatedKeypair::generate().to_seed());
    let resolver = Resolver::new().with(i2p_adapter(transport, noise));
    let hints = [Hint::parse(&format!("i2p:{ticket}")).unwrap()];
    let resolved = resolver
        .resolve(&LogAddress::new(log, "index.gmi"), &hints)
        .await
        .unwrap();
    assert_eq!(resolved.via.0, "i2p");
    let digest = resolved.selected.body.content.digest();
    resolver
        .content(log, digest, &hints, 2 * 1024 * 1024)
        .await
        .unwrap()
}

pub(super) async fn make_local_release(
    holder_ticket: &str,
    tampered: bool,
) -> ([u8; 32], EditionChain, Arc<HeldContent>) {
    let snapshot = site("Still here.");
    let mut bytes = snapshot.encode().unwrap();
    let mut digest = snapshot.digest().unwrap();
    if tampered {
        bytes = b"not the release".to_vec();
        digest = HeldContent::new(bytes.as_slice()).digest();
    }
    let content = Arc::new(HeldContent::new(bytes));
    let signer = SigningKey::generate();
    let log = *signer.verifying_key().as_bytes();
    let edition = EditionWriter::new(signer)
        .append(&EditionBody {
            kind: EditionKind::Site,
            content: ContentRef::Snapshot {
                digest: EditionId(digest),
            },
            provenance: Provenance {
                source: "release-i2p-test".into(),
                created_ms: 1,
            },
            fork_of: None,
            hints: vec![format!("i2p:{holder_ticket}")],
            sealed: None,
        })
        .unwrap();
    let store = Holder::new(MemoryBackend::new());
    store.hold(&[edition]).await;
    let chain = store.chain(&log).await.unwrap().unwrap();
    (log, chain, content)
}

pub(super) async fn push_prepared(
    bridge: Bridge,
    holder_ticket: &str,
    log: [u8; 32],
    chain: &EditionChain,
    content: &Arc<HeldContent>,
    timeout: Duration,
) {
    let session = open_client_session(bridge, timeout).await;
    let transport = I2pTransport::new(session, &UnassociatedKeypair::generate(), Vec::new())
        .with_connect_timeout(timeout);
    let peer = transport.add_peer_ticket(holder_ticket).unwrap();
    let target = murm_holder::HolderTarget {
        holder: peer,
        reach: murm_holder::Reach::Peer(peer),
    };
    let noise = Ed25519Keypair::from_seed(UnassociatedKeypair::generate().to_seed());
    let dialer = TransportDialer::new("i2p", transport, noise);
    let mut replication = murm_holder::Replication::new(
        log,
        chain.head().id.0,
        chain.head().seq_num,
        vec![peer.to_bytes()],
    )
    .with_content();
    let targets = [target];
    let dialers: [&dyn murm_holder::Dial; 1] = [&dialer];
    let rounds = push(chain, log, &targets, &dialers).await;
    assert!(rounds[0].result.is_ok(), "{rounds:?}");
    let rounds = push_content(content, log, &targets, &dialers).await;
    assert!(rounds[0].result.is_ok(), "{rounds:?}");
    let rounds = request_acks(&mut replication, &targets, &dialers).await;
    assert!(rounds[0].result.is_ok(), "{rounds:?}");
    assert_eq!(replication.status(), ReplicationStatus::Replicated);
}

async fn check_refusals(root: &Path, custody: &Custody, router: &I2pRouter) {
    let log = [7u8; 32];
    let mut no_carriers = i2p_only_settings(&[log]);
    no_carriers.i2p = false;
    assert!(open_i2p_holder(root, custody, no_carriers, None).await.is_err());

    let bad_hint = "noise+tcp://203.0.113.9:7000/1111111111111111111111111111111111111111111111111111111111111111";
    let mut direct_hint = i2p_only_settings(&[log]);
    direct_hint.logs[0].hints = vec![bad_hint.into()];
    let err = open_i2p_holder(root, custody, direct_hint, Some(router.clone()))
        .await
        .err()
        .unwrap();
    assert!(err.contains("direct address") && err.contains(bad_hint), "{err}");

    let peer =
        transport::PeerID::from_bytes(&UnassociatedKeypair::generate().public_key().to_bytes())
            .unwrap();
    let direct_addr = [PeerAddr::Direct("203.0.113.8:7000".parse().unwrap())];
    let bad_ticket = transport::encode_peer_ticket(peer, &direct_addr).unwrap();
    let mut direct_ticket = i2p_only_settings(&[log]);
    direct_ticket.iroh = true;
    direct_ticket.relay_only = true;
    direct_ticket.peer_tickets = vec![bad_ticket.clone()];
    let err = open_i2p_holder(root, custody, direct_ticket, Some(router.clone()))
        .await
        .err()
        .unwrap();
    assert!(err.contains("direct address") && err.contains(&bad_ticket), "{err}");
}

async fn assert_second_holder_refreshes_from_i2p_hint(
    temp: &Path,
    router: &I2pRouter,
    bridge: Bridge,
    first_ticket: &str,
    good_log: [u8; 32],
    expected_bytes: &[u8],
) {
    let follower_custody = custody(&temp.join("follower"));
    let follower_root = temp.join("follower-data");
    let mut settings = i2p_only_settings(&[good_log]);
    settings.logs[0].hints = vec![format!("i2p:{first_ticket}")];
    let follower = open_i2p_holder(&follower_root, &follower_custody, settings, Some(router.clone()))
        .await
        .unwrap();
    wait_holder_reachable(&follower, true, Duration::from_secs(10)).await;
    let follower_ticket = follower.i2p_ticket().unwrap().to_owned();
    let follower_web = follower.i2p_web_address().unwrap().to_owned();

    let browser = open_client_session(bridge, Duration::from_secs(5)).await;
    let path = format!("/{}/", hex32(&good_log));
    let html = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let reply = fetch_http_over_i2p(&browser, &follower_web, &path, Duration::from_secs(5)).await;
            if reply.starts_with("HTTP/1.1 200") {
                return reply;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    assert!(html.contains("Still here."), "{html}");
    let pulled = resolve_over_i2p(bridge, &follower_ticket, good_log, Duration::from_secs(10)).await;
    assert_eq!(pulled, expected_bytes);
    drop(browser);
    follower.close().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_i2p_only_holder_serves_readers_and_web_pages_across_restarts_and_router_stops() {
    let fixture = SamFixture::start().await;
    let sam_addr = fixture.bridge().addr();
    let temp = tempfile::tempdir().unwrap();
    let custody = custody(temp.path());
    let root = temp.path().join("data");
    let router = I2pRouter::open(temp.path().join("router"), &I2pSettings::external(sam_addr)).unwrap();

    check_refusals(&root, &custody, &router).await;

    let initial = open_i2p_holder(&root, &custody, i2p_only_settings(&[]), Some(router.clone()))
        .await
        .unwrap();
    assert!(initial.ticket().is_empty(), "no iroh endpoint opened");
    assert_eq!(initial.web_address(), None);
    let first_ticket = initial.i2p_ticket().unwrap().to_owned();
    let first_web = initial.i2p_web_address().unwrap().to_owned();
    assert!(
        !first_ticket.ends_with(&first_web),
        "receiving and web destinations are distinct"
    );
    initial.close().await.unwrap();

    let (good_log, good_chain, good_content) = make_local_release(&first_ticket, false).await;
    let (bad_log, bad_chain, bad_content) = make_local_release(&first_ticket, true).await;

    let holder = open_i2p_holder(
        &root,
        &custody,
        i2p_only_settings(&[good_log, bad_log]),
        Some(router.clone()),
    )
    .await
    .unwrap();
    assert_eq!(holder.i2p_ticket(), Some(first_ticket.as_str()));
    assert_eq!(holder.i2p_web_address(), Some(first_web.as_str()));
    wait_holder_reachable(&holder, true, Duration::from_secs(10)).await;

    push_prepared(
        fixture.bridge(),
        &first_ticket,
        good_log,
        &good_chain,
        &good_content,
        Duration::from_secs(10),
    )
    .await;
    push_prepared(
        fixture.bridge(),
        &first_ticket,
        bad_log,
        &bad_chain,
        &bad_content,
        Duration::from_secs(10),
    )
    .await;

    let fetched = resolve_over_i2p(fixture.bridge(), &first_ticket, good_log, Duration::from_secs(10)).await;
    assert_eq!(fetched, good_content.bytes());

    assert_second_holder_refreshes_from_i2p_hint(
        temp.path(),
        &router,
        fixture.bridge(),
        &first_ticket,
        good_log,
        good_content.bytes(),
    )
    .await;

    let browser = open_client_session(fixture.bridge(), Duration::from_secs(5)).await;
    let good_path = format!("/{}/", hex32(&good_log));
    let bad_path = format!("/{}/", hex32(&bad_log));
    let html = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let reply = fetch_http_over_i2p(&browser, &first_web, &good_path, Duration::from_secs(5)).await;
            if reply.starts_with("HTTP/1.1 200") {
                return reply;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    assert!(html.contains("Still here."), "{html}");
    let refused = fetch_http_over_i2p(&browser, &first_web, &bad_path, Duration::from_secs(5)).await;
    assert!(refused.starts_with("HTTP/1.1 404"), "{refused}");
    let about = fetch_http_over_i2p(&browser, &first_web, "/gateway.json", Duration::from_secs(5)).await;
    assert!(about.contains("\"i2p\"") && about.contains("i2p_first_hop"), "{about}");
    drop(browser);

    holder.close().await.unwrap();
    let holder = open_i2p_holder(
        &root,
        &custody,
        i2p_only_settings(&[good_log, bad_log]),
        Some(router.clone()),
    )
    .await
    .unwrap();
    assert_eq!(holder.i2p_ticket(), Some(first_ticket.as_str()));
    assert_eq!(holder.i2p_web_address(), Some(first_web.as_str()));
    wait_holder_reachable(&holder, true, Duration::from_secs(10)).await;

    fixture.shutdown().await;
    wait_holder_reachable(&holder, false, Duration::from_secs(10)).await;

    let restarted = SamFixture::start_at(sam_addr).await.unwrap();
    wait_holder_reachable(&holder, true, Duration::from_secs(15)).await;

    let browser = open_client_session(restarted.bridge(), Duration::from_secs(5)).await;
    let recovered = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let reply = fetch_http_over_i2p(&browser, &first_web, &good_path, Duration::from_secs(5)).await;
            if reply.starts_with("HTTP/1.1 200") {
                return reply;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap();
    assert!(recovered.contains("Still here."), "{recovered}");
    let again = resolve_over_i2p(restarted.bridge(), &first_ticket, good_log, Duration::from_secs(10)).await;
    assert_eq!(again, good_content.bytes());
    drop(browser);

    holder.close().await.unwrap();
    router.shutdown().await.unwrap();
    restarted.shutdown().await;
}
