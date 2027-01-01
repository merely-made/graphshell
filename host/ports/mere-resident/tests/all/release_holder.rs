use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use dramatis_resident::custody_host::{CustodyPersonas, ResidentCustody, ResidentDeviceKeys};
use mere_resident::resident_holder::{
    HeldLogSettings, HolderLane, HolderLaneSettings, ResidentHolder,
};
use mere_resident::settings::hex32;
use muniment::MemoryBackend;
use murm_resolve::{Holder, LogAddress, P2pandaAdapter, Resolver, release_alpn};
use murm_sync::IrohOverlay;
use murm_sync::overlay::HostPolicy;
use murm_sync::sync_lane::SyncLane;
use personae::Ed25519Keypair;
use stickleback::edition::{
    ContentRef, EditionBody, EditionId, EditionKind, EditionWriter, Provenance, SigningKey,
    edition_topic,
};
use transport::security::SetupLimits;
use transport::{BindIps, IngressContext, IrohTransport, Transport};

#[path = "../common/mod.rs"]
mod common;

const PATIENCE: Duration = Duration::from_secs(60);

pub(super) struct Publisher {
    pub(super) log: [u8; 32],
    pub(super) hint: String,
    pub(super) serving: tokio::task::JoinHandle<()>,
}

impl Publisher {
    pub(super) async fn start(editions: u8) -> Self {
        let signer = SigningKey::generate();
        let mut writer = EditionWriter::new(signer.clone());
        let store = Holder::new(MemoryBackend::new());
        for seed in 1..=editions {
            let edition = writer
                .append(&EditionBody {
                    kind: EditionKind::Site,
                    content: ContentRef::Snapshot {
                        digest: EditionId([seed; 32]),
                    },
                    provenance: Provenance {
                        source: "release-holder-test".into(),
                        created_ms: u64::from(seed),
                    },
                    fork_of: None,
                    hints: vec![],
                    sealed: None,
                })
                .unwrap();
            store.hold(std::slice::from_ref(&edition)).await;
        }
        let noise = Ed25519Keypair::from_seed([7; 32]);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let hint = format!(
            "noise+tcp://{}/{}",
            listener.local_addr().unwrap(),
            hex32(&noise.public_key().to_bytes())
        );
        let serving = tokio::task::spawn_local(async move {
            let lane = SyncLane::new(release_alpn(), 4, SetupLimits::default());
            while let Ok((tcp, _)) = listener.accept().await {
                let ingress = IngressContext::noise();
                let _ = lane
                    .serve_noise(&noise, tcp, &ingress, |_| true, store.session())
                    .await;
            }
        });
        Self {
            log: *signer.verifying_key().as_bytes(),
            hint,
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

fn local() -> HostPolicy {
    HostPolicy {
        mdns: None,
        relay_urls: Vec::new(),
        bind: BindIps::LOOPBACK,
    }
}

async fn open(
    root: &Path,
    custody: &(Arc<dyn ResidentCustody>, std::path::PathBuf),
    logs: Vec<HeldLogSettings>,
) -> ResidentHolder {
    let (host, wallet) = custody;
    let personas = Arc::new(CustodyPersonas {
        custody: host.clone(),
        wallet_root: wallet.clone(),
    });
    let keys = ResidentDeviceKeys::new(host.clone(), wallet.clone(), host.device_label());
    let settings = HolderLaneSettings {
        logs,
        ..HolderLaneSettings::default()
    };
    match HolderLane::open(root, Some(&settings), local(), personas, &keys).await {
        HolderLane::Open(holder) => holder,
        HolderLane::Unavailable(reason) => panic!("holder unavailable: {reason}"),
        HolderLane::Off => panic!("holder off"),
    }
}

async fn read(holder: &ResidentHolder, log: [u8; 32], patience: Duration) -> Option<usize> {
    let carrier = IrohTransport::builder_from_seed_ref(&fresh_seed())
        .loopback()
        .alpns(vec![release_alpn()])
        .bind()
        .await
        .unwrap();
    let overlay = IrohOverlay::builder()
        .discovery()
        .mount(Arc::new(carrier))
        .await
        .unwrap();
    overlay
        .set_topics(overlay.local_peer_id(), &[*edition_topic(&log).as_bytes()])
        .await
        .unwrap();
    overlay.add_peer_ticket(holder.ticket()).await.unwrap();
    let resolver = Resolver::new().with(P2pandaAdapter::new(overlay));
    let address = LogAddress::new(log, "index.gmi");
    tokio::time::timeout(patience, async {
        loop {
            if let Ok(read) = resolver.resolve(&address, &[]).await {
                return read.chain.editions().len();
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    })
    .await
    .ok()
}

fn fresh_seed() -> [u8; 32] {
    *SigningKey::generate().as_bytes()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn held_logs_outlive_their_publisher_and_a_restart_until_unlisted() {
    let temp = tempfile::tempdir().unwrap();
    let custody = common::open_custody(temp.path());
    let root = temp.path().join("data");
    tokio::task::LocalSet::new()
        .run_until(async {
            let (kept, dropped) = (Publisher::start(3).await, Publisher::start(2).await);
            let both = vec![kept.listed(), dropped.listed()];

            let holder = open(&root, &custody, both).await;
            let ticket_key = ticket_peer(&holder).await;
            assert_eq!(read(&holder, kept.log, PATIENCE).await, Some(3));
            assert_eq!(read(&holder, dropped.log, PATIENCE).await, Some(2));
            kept.serving.abort();
            dropped.serving.abort();
            holder.close().await.unwrap();

            let holder = open(&root, &custody, vec![kept.listed()]).await;
            assert_eq!(ticket_peer(&holder).await, ticket_key);
            assert_eq!(read(&holder, kept.log, PATIENCE).await, Some(3));
            holder.close().await.unwrap();

            let holder = open(&root, &custody, vec![dropped.listed(), kept.listed()]).await;
            assert_eq!(read(&holder, kept.log, PATIENCE).await, Some(3));
            assert_eq!(
                read(&holder, dropped.log, Duration::from_secs(15)).await,
                None,
                "a log left out of the list once is gone, though listed again"
            );
            holder.close().await.unwrap();
        })
        .await;
}

async fn ticket_peer(holder: &ResidentHolder) -> transport::PeerID {
    let carrier = IrohTransport::builder_from_seed_ref(&fresh_seed())
        .loopback()
        .bind()
        .await
        .unwrap();
    let overlay = IrohOverlay::builder()
        .mount(Arc::new(carrier))
        .await
        .unwrap();
    overlay.add_peer_ticket(holder.ticket()).await.unwrap()
}
