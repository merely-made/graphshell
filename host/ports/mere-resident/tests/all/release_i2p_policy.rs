use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use dramatis_resident::custody_host::{CustodyPersonas, ResidentDeviceKeys};
use mere_resident::resident_holder::{
    HeldLogSettings, HolderLane, HolderLaneSettings, I2pRouter, I2pSettings, WebSettings,
};
use mere_resident::resident_releases::{ReleaseLane, ReleaseLaneSettings, ReleasePublisher};
use mere_resident::settings::hex32;
use personae::{Ed25519Keypair, UnassociatedKeypair};
use release_gateway::HttpListenerPolicyV1;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tracing_subscriber::fmt::MakeWriter;
use transport::PeerAddr;
use transport::i2p::fixture::SamFixture;

use super::release_i2p::{i2p_only_settings, no_relay_policy, open_i2p_holder};
use super::release_i2p_fixes::{Keys, open_dual_holder};
use super::release_web::custody;

#[derive(Clone, Default)]
struct LogBuffer(Arc<Mutex<Vec<u8>>>);

struct BufferGuard(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for BufferGuard {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for LogBuffer {
    type Writer = BufferGuard;

    fn make_writer(&'a self) -> Self::Writer {
        BufferGuard(self.0.clone())
    }
}

impl LogBuffer {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fix4_unavailable_lanes_keep_entries_in_status_and_log_only_index() {
    let temp = tempfile::tempdir().unwrap();
    let (host, wallet) = custody(temp.path());
    let personas = Arc::new(CustodyPersonas {
        custody: host.clone(),
        wallet_root: wallet.clone(),
    });
    let device_keys = ResidentDeviceKeys::new(host.clone(), wallet.clone(), host.device_label());

    let peer =
        transport::PeerID::from_bytes(&UnassociatedKeypair::generate().public_key().to_bytes())
            .unwrap();
    let secret_direct_ticket = transport::encode_peer_ticket(
        peer,
        &[PeerAddr::Direct("203.0.113.44:7777".parse().unwrap())],
    )
    .unwrap();
    let relay_ticket = transport::encode_peer_ticket(
        peer,
        &[PeerAddr::Relay("https://relay.example/".parse().unwrap())],
    )
    .unwrap();

    let mut bad_holder = HolderLaneSettings {
        iroh: true,
        i2p: false,
        relay_only: true,
        peer_tickets: vec![relay_ticket.clone(), secret_direct_ticket.clone()],
        logs: vec![HeldLogSettings {
            log: hex32(&[0x33; 32]),
            hints: Vec::new(),
            max_editions: 8,
            hold_until_ms: None,
            max_content_bytes: 1024 * 1024,
        }],
        web: Some(WebSettings {
            listener: Some(HttpListenerPolicyV1::loopback(0)),
            onion: false,
            i2p: false,
            logs: vec![hex32(&[0x33; 32])],
            front: None,
        }),
        ..HolderLaneSettings::default()
    };

    let lane = HolderLane::open(
        &temp.path().join("h1"),
        Some(&bad_holder),
        no_relay_policy(),
        personas.clone(),
        &device_keys,
    )
    .await;
    match &lane {
        HolderLane::Unavailable(status) => assert!(status.contains(&secret_direct_ticket)),
        _ => panic!("expected unavailable holder"),
    }

    let secret_i2p_ticket = "mi2p1.nothex.secret-destination-leak.b32.i2p";
    let pub_keys = Arc::new(Keys {
        pair: Ed25519Keypair::from_seed([0x71; 32]),
    });
    let pub_settings = ReleaseLaneSettings {
        holders: vec![relay_ticket, secret_i2p_ticket.into()],
        relay_only: true,
    };
    let pub_err = ReleasePublisher::open(
        temp.path().join("p1"),
        &pub_settings,
        no_relay_policy(),
        pub_keys,
    )
    .await
    .err()
    .unwrap();
    assert!(pub_err.contains(secret_i2p_ticket), "{pub_err}");
    let pub_lane = ReleaseLane::Unavailable(pub_err);

    bad_holder.peer_tickets.clear();
    let valid_peer_hex = hex32(&UnassociatedKeypair::generate().public_key().to_bytes());
    let bad_peer_hex = hex32(&UnassociatedKeypair::generate().public_key().to_bytes());
    let secret_hint = format!("noise+tcp://203.0.113.99:9000/{bad_peer_hex}");
    bad_holder.logs[0].hints = vec![format!("peer:{valid_peer_hex}"), secret_hint.clone()];
    let hint_lane = HolderLane::open(
        &temp.path().join("h2"),
        Some(&bad_holder),
        no_relay_policy(),
        personas,
        &device_keys,
    )
    .await;
    match &hint_lane {
        HolderLane::Unavailable(status) => assert!(status.contains(&secret_hint), "{status}"),
        _ => panic!("expected unavailable holder for direct hint"),
    }

    let buffer = LogBuffer::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(buffer.clone())
        .without_time()
        .with_ansi(false)
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        lane.log_unavailable();
        hint_lane.log_unavailable();
        pub_lane.log_unavailable();
    });
    let logged = buffer.text();
    assert!(
        !logged.contains(&secret_direct_ticket),
        "ticket leaked to log: {logged}"
    );
    assert!(
        !logged.contains("203.0.113.44"),
        "IP leaked to log: {logged}"
    );
    assert!(
        !logged.contains(&secret_hint),
        "hint leaked to log: {logged}"
    );
    assert!(
        !logged.contains("203.0.113.99"),
        "hint IP leaked to log: {logged}"
    );
    assert!(
        !logged.contains(secret_i2p_ticket),
        "I2P ticket leaked to log: {logged}"
    );
    assert!(
        !logged.contains("secret-destination-leak"),
        "destination leaked to log: {logged}"
    );
    assert!(
        logged.contains("peer_tickets[1]"),
        "missing ticket index in log: {logged}"
    );
    assert!(
        logged.contains("logs[0].hints[1]"),
        "missing hint index in log: {logged}"
    );
    assert!(
        logged.contains("holders[1]"),
        "missing holder index in log: {logged}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fix5_immediate_sam_session_close_waits_before_reacquiring() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let sam_addr = listener.local_addr().unwrap();
    let creates = Arc::new(AtomicUsize::new(0));
    let stop_fake = Arc::new(AtomicBool::new(false));
    let creates_bg = creates.clone();
    let stop_bg = stop_fake.clone();
    let server = tokio::spawn(async move {
        while !stop_bg.load(Ordering::Relaxed) {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let creates_conn = creates_bg.clone();
            tokio::spawn(async move {
                let (reader, mut writer) = stream.into_split();
                let mut lines = BufReader::new(reader).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if line.starts_with("HELLO VERSION") {
                        let _ = writer.write_all(b"HELLO REPLY RESULT=OK VERSION=3.1\n").await;
                    } else if line.starts_with("SESSION CREATE") {
                        creates_conn.fetch_add(1, Ordering::SeqCst);
                        let _ = writer
                            .write_all(b"SESSION STATUS RESULT=OK DESTINATION=fake\n")
                            .await;
                        return;
                    }
                }
            });
        }
    });

    let temp = tempfile::tempdir().unwrap();
    let holder_custody = custody(temp.path());
    let router =
        I2pRouter::open(temp.path().join("router"), &I2pSettings::external(sam_addr)).unwrap();
    let mut settings = i2p_only_settings(&[]);
    settings.web = None;
    let holder = open_i2p_holder(
        &temp.path().join("holder"),
        &holder_custody,
        settings,
        Some(router.clone()),
    )
    .await
    .unwrap();

    tokio::time::sleep(Duration::from_millis(180)).await;
    let seen = creates.load(Ordering::SeqCst);
    holder.close().await.unwrap();
    router.shutdown().await.unwrap();
    stop_fake.store(true, Ordering::Relaxed);
    server.abort();

    assert!(
        seen <= 2,
        "immediate SAM session drop spun without waiting: {seen} SESSION CREATE calls in 180ms"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fix6_iroh_endpoint_creation_checked_at_bind_point() {
    let fixture = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let holder_custody = custody(temp.path());
    let router = I2pRouter::open(
        temp.path().join("router"),
        &I2pSettings::external(fixture.bridge().addr()),
    )
    .unwrap();

    let i2p_holder = open_i2p_holder(
        &temp.path().join("i2p-holder"),
        &holder_custody,
        i2p_only_settings(&[]),
        Some(router.clone()),
    )
    .await
    .unwrap();
    assert_eq!(i2p_holder.iroh_endpoints_opened(), 0);
    let ticket = i2p_holder.i2p_ticket().unwrap().to_owned();
    i2p_holder.close().await.unwrap();

    let pub_keys = Arc::new(Keys {
        pair: Ed25519Keypair::from_seed([0x81; 32]),
    });
    let i2p_publisher = ReleasePublisher::open_with_i2p(
        temp.path().join("i2p-pub"),
        &ReleaseLaneSettings {
            holders: vec![ticket],
            relay_only: true,
        },
        no_relay_policy(),
        pub_keys,
        Some(router.clone()),
    )
    .await
    .unwrap();
    assert_eq!(i2p_publisher.iroh_endpoints_opened(), 0);
    i2p_publisher.close().await.unwrap();

    let dual_holder = open_dual_holder(
        &temp.path().join("dual-holder"),
        &holder_custody,
        None,
        HolderLaneSettings {
            iroh: true,
            i2p: false,
            ..HolderLaneSettings::default()
        },
        None,
    )
    .await
    .unwrap();
    assert_eq!(dual_holder.iroh_endpoints_opened(), 1);
    dual_holder.close().await.unwrap();

    router.shutdown().await.unwrap();
    fixture.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn fix8_i2p_only_holder_without_web_refuses_direct_noise_tcp_hint() {
    let fixture = SamFixture::start().await;
    let temp = tempfile::tempdir().unwrap();
    let holder_custody = custody(temp.path());
    let router = I2pRouter::open(
        temp.path().join("router"),
        &I2pSettings::external(fixture.bridge().addr()),
    )
    .unwrap();

    let peer_hex = hex32(&UnassociatedKeypair::generate().public_key().to_bytes());
    let bad_hint = format!("noise+tcp://203.0.113.9:7000/{peer_hex}");
    let mut settings = i2p_only_settings(&[[0x55; 32]]);
    settings.web = None;
    settings.logs[0].hints = vec![bad_hint.clone()];

    let err = match open_i2p_holder(
        &temp.path().join("holder"),
        &holder_custody,
        settings,
        Some(router.clone()),
    )
    .await
    {
        Ok(holder) => {
            let _ = holder.close().await;
            panic!("expected I2P-only holder without web to refuse direct noise+tcp hint");
        },
        Err(err) => err,
    };
    assert!(
        err.contains("direct address") && err.contains(&bad_hint),
        "{err}"
    );

    router.shutdown().await.unwrap();
    fixture.shutdown().await;
}
