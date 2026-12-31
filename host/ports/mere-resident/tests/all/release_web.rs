use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use dramatis_resident::custody_host::{CustodyPersonas, ResidentCustody, ResidentDeviceKeys};
use iroh_relay::server::{RelayConfig, Server, ServerConfig};
use mere_resident::resident_holder::{
    HeldLogSettings, HolderLane, HolderLaneSettings, ResidentHolder, WebSettings,
};
use mere_resident::settings::hex32;
use muniment::MemoryBackend;
use murm_resolve::{Holder, release_alpn};
use murm_sync::overlay::HostPolicy;
use murm_sync::sync_lane::SyncLane;
use release_gateway::HttpListenerPolicyV1;
use site_model::{Page, PublishedPageV1, PublishedSnapshotV1, SiteFormat};
use stickleback::edition::{
    ContentRef, EditionBody, EditionId, EditionKind, EditionWriter, Provenance, SigningKey,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use transport::content::{ContentSource, HeldContent};
use transport::security::SetupLimits;
use transport::{BindIps, IrohTransport, PeerAddr, RelayUrl, Transport};

#[path = "../common/mod.rs"]
pub(super) mod common;

struct Pages(Arc<HeldContent>);

impl ContentSource for Pages {
    fn content(&self, digest: &[u8; 32]) -> Option<Arc<HeldContent>> {
        (self.0.digest() == *digest).then(|| self.0.clone())
    }
}

pub(super) struct Publisher {
    pub(super) log: [u8; 32],
    pub(super) hint: String,
    pub(super) ticket: String,
    pub(super) serving: tokio::task::JoinHandle<()>,
}

pub(super) fn site(text: &str) -> PublishedSnapshotV1 {
    let metadata = Page {
        path: "index.gmi".into(),
        author: "A. Writer".into(),
        language: "en".into(),
        classification: 0,
        published: String::new(),
        modified: String::new(),
        abstract_source: "# Home\n".into(),
    };
    let source = format!("# Home\n{text}\n").into_bytes();
    PublishedSnapshotV1 {
        version: 1,
        format: SiteFormat::Gemini,
        pages: [("/index.gmi".into(), PublishedPageV1 { metadata, source })].into(),
    }
}

impl Publisher {
    pub(super) async fn start(relay: &RelayUrl, tampered: bool) -> Self {
        let snapshot = site("Still here.");
        let mut bytes = snapshot.encode().unwrap();
        let mut digest = snapshot.digest().unwrap();
        if tampered {
            bytes = b"not the release".to_vec();
            digest = HeldContent::new(bytes.as_slice()).digest();
        }
        let content = Arc::new(HeldContent::new(bytes));
        let signer = SigningKey::generate();
        let edition = EditionWriter::new(signer.clone())
            .append(&EditionBody {
                kind: EditionKind::Site,
                content: ContentRef::Snapshot {
                    digest: EditionId(digest),
                },
                provenance: Provenance {
                    source: "release-web-test".into(),
                    created_ms: 1,
                },
                fork_of: None,
                hints: vec![],
                sealed: None,
            })
            .unwrap();
        let store = Holder::new(MemoryBackend::new());
        store.hold(&[edition]).await;
        let carrier = IrohTransport::builder_from_seed_ref(SigningKey::generate().as_bytes())
            .alpns(vec![release_alpn()])
            .relay_url(relay.clone())
            .relay_only()
            .bind()
            .await
            .unwrap();
        let ticket = carrier.ticket().await.unwrap();
        let hint = format!("peer:{}", hex32(&carrier.local_peer_id().to_bytes()));
        let source: Arc<dyn ContentSource> = Arc::new(Pages(content));
        let serving = tokio::task::spawn_local(async move {
            let lane = SyncLane::new(release_alpn(), 4, SetupLimits::default());
            while let Ok(accepted) = carrier.accept(release_alpn()).await {
                let session = store.session().with_content(source.clone());
                let _ = lane.serve_native(accepted, |_| true, session).await;
            }
        });
        Self {
            log: *signer.verifying_key().as_bytes(),
            hint,
            ticket,
            serving,
        }
    }

    fn listed(&self) -> HeldLogSettings {
        HeldLogSettings {
            log: hex32(&self.log),
            hints: vec![self.hint.clone()],
            max_editions: 8,
            hold_until_ms: None,
            max_content_bytes: 1024 * 1024,
        }
    }
}

async fn get(address: SocketAddr, path: &str) -> String {
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    let ask = format!("GET {path} HTTP/1.1\r\nhost: test\r\nconnection: close\r\n\r\n");
    stream.write_all(ask.as_bytes()).await.unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).await.unwrap();
    answer
}

pub(super) async fn page(
    holder: &ResidentHolder,
    log: &[u8; 32],
    patience: Duration,
    text: &str,
) -> Option<String> {
    let address = holder.web_address().unwrap();
    let path = format!("/{}/", hex32(log));
    tokio::time::timeout(patience, async {
        loop {
            let answer = get(address, &path).await;
            if answer.starts_with("HTTP/1.1 200") && answer.contains(text) {
                return answer;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    })
    .await
    .ok()
}

pub(super) fn settings(publishers: &[&Publisher]) -> HolderLaneSettings {
    HolderLaneSettings {
        logs: publishers.iter().map(|p| p.listed()).collect(),
        peer_tickets: publishers.iter().map(|p| p.ticket.clone()).collect(),
        relay_only: true,
        web: Some(WebSettings {
            listener: Some(HttpListenerPolicyV1::loopback(0)),
            onion: false,
            i2p: false,
            logs: publishers.iter().map(|p| hex32(&p.log)).collect(),
            front: None,
        }),
        ..HolderLaneSettings::default()
    }
}

pub(super) async fn relay() -> (Server, RelayUrl) {
    let mut config = ServerConfig::default();
    config.relay = Some(RelayConfig::new((Ipv4Addr::LOCALHOST, 0)));
    let server = Server::spawn(config).await.unwrap();
    let url = format!("http://{}", server.http_addr().unwrap());
    (server, url.parse().unwrap())
}

pub(super) fn policy(relay: &RelayUrl) -> HostPolicy {
    HostPolicy {
        mdns: None,
        relay_urls: vec![relay.clone()],
        bind: BindIps::LOOPBACK,
    }
}

pub(super) type Custody = (Arc<dyn ResidentCustody>, PathBuf);

pub(super) fn custody(root: &Path) -> Custody {
    common::open_custody(root)
}

pub(super) async fn open_holder(
    root: &Path,
    (host, wallet): &Custody,
    relay: &RelayUrl,
    settings: HolderLaneSettings,
) -> Result<ResidentHolder, String> {
    let personas = Arc::new(CustodyPersonas {
        custody: host.clone(),
        wallet_root: wallet.clone(),
    });
    let keys = ResidentDeviceKeys::new(host.clone(), wallet.clone(), host.device_label());
    match HolderLane::open(root, Some(&settings), policy(relay), personas, &keys).await {
        HolderLane::Open(holder) => Ok(holder),
        HolderLane::Unavailable(reason) => Err(reason),
        HolderLane::Off => panic!("holder off"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_held_release_opens_on_the_web_after_its_publisher_leaves() {
    let (_server, relay) = relay().await;
    let temp = tempfile::tempdir().unwrap();
    let custody = common::open_custody(temp.path());
    let root = temp.path().join("data");
    let open = async |settings| open_holder(&root, &custody, &relay, settings).await;
    tokio::task::LocalSet::new()
        .run_until(async {
            let good = Publisher::start(&relay, false).await;
            let bad = Publisher::start(&relay, true).await;
            let both = settings(&[&good, &bad]);
            let (_, addrs) = transport::decode_peer_ticket(&good.ticket).unwrap();
            assert!(addrs.iter().all(|addr| matches!(addr, PeerAddr::Relay(_))));

            let holder = open(both.clone()).await.unwrap();
            let shown = page(&holder, &good.log, Duration::from_secs(60), "").await;
            let shown = shown.expect("the release is on the web");
            assert!(shown.contains("Still here."), "{shown}");
            good.serving.abort();
            assert!(page(&holder, &good.log, Duration::from_secs(5), "").await.is_some());
            let refused = page(&holder, &bad.log, Duration::from_secs(5), "").await;
            assert_eq!(refused, None, "content that is not a release is not served");
            holder.close().await.unwrap();

            let mut only = settings(&[&good]);
            only.logs.push(bad.listed());
            let holder = open(only).await.unwrap();
            assert!(page(&holder, &good.log, Duration::from_secs(20), "").await.is_some());
            let front = get(holder.web_address().unwrap(), "/").await;
            assert!(front.contains(&format!("location: /{}/", hex32(&good.log))));
            let private = page(&holder, &bad.log, Duration::from_secs(2), "").await;
            assert_eq!(private, None, "a held log is only on the web when listed for it");
            holder.close().await.unwrap();

            let mut nowhere = both.clone();
            nowhere.web.as_mut().unwrap().listener = None;
            assert!(open(nowhere.clone()).await.err().unwrap().contains("onion"));
            #[cfg(not(feature = "tor"))]
            {
                nowhere.web.as_mut().unwrap().onion = true;
                assert!(open(nowhere.clone()).await.err().unwrap().contains("no Tor"));
            }
            #[cfg(not(feature = "i2p"))]
            {
                let mut no_i2p = both.clone();
                no_i2p.i2p = true;
                assert!(open(no_i2p).await.err().unwrap().contains("no I2P"));
                let mut no_i2p_web = both.clone();
                no_i2p_web.web.as_mut().unwrap().listener = None;
                no_i2p_web.web.as_mut().unwrap().i2p = true;
                assert!(open(no_i2p_web).await.err().unwrap().contains("no I2P"));

                let mut pasted_i2p_hint = settings(&[&good]);
                pasted_i2p_hint.logs[0].hints.insert(
                    0,
                    format!("i2p:mi2p1.{}.{}.b32.i2p", "a".repeat(64), "b".repeat(52)),
                );
                let holder_with_hint = open(pasted_i2p_hint).await.expect(
                    "an i2p: hint with I2P off must be skipped rather than taking down the holder",
                );
                assert!(
                    page(&holder_with_hint, &good.log, Duration::from_secs(20), "Still here.")
                        .await
                        .is_some()
                );
                assert!(
                    holder_with_hint
                        .status_note()
                        .is_some_and(|note| note.contains("i2p")),
                    "status must note skipped i2p: hints once"
                );
                holder_with_hint.close().await.unwrap();
            }
            let mut exposed = both.clone();
            exposed.relay_only = false;
            assert!(open(exposed).await.err().unwrap().contains("relay_only"));
            let mut exposed = both;
            let (peer, _) = transport::decode_peer_ticket(&bad.ticket).unwrap();
            let direct = [PeerAddr::Direct("203.0.113.7:7000".parse().unwrap())];
            exposed.peer_tickets = vec![transport::encode_peer_ticket(peer, &direct).unwrap()];
            let refused = open(exposed).await.err().unwrap();
            assert!(refused.contains("direct address"), "{refused}");
        })
        .await;
}
