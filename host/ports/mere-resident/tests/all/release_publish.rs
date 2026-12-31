use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use mere_resident::resident_holder::{HeldLogSettings, HolderLaneSettings, ResidentHolder, WebSettings};
use mere_resident::resident_releases::{
    ReleaseKeys, ReleaseLaneSettings, ReleasePublisher, ReleaseStatus,
};
use mere_resident::settings::hex32;
use murm_holder::ReplicationStatus;
use personae::Ed25519Keypair;
use release_gateway::HttpListenerPolicyV1;
use mere_resident::resident::{DjinnResident, MeshAuthor};
use mere_resident::resident_releases::{ReleaseHandle, ReleaseLane};
use mere_resident::resident_site::GeminiListenerPolicyV1;
use transport::RelayUrl;

use super::release_web::{common, custody, open_holder, page, policy, relay, site};

struct Keys {
    pair: Ed25519Keypair,
    locked: AtomicBool,
}

impl ReleaseKeys for Keys {
    fn create(&self) -> Result<[u8; 32], String> {
        self.sign([0; 32], b"").map(|_| self.pair.public_key().to_bytes())
    }

    fn sign(&self, _log: [u8; 32], message: &[u8]) -> Result<[u8; 64], String> {
        match self.locked.load(Ordering::SeqCst) {
            true => Err("the vault is locked".into()),
            false => Ok(self.pair.sign(message).to_bytes()),
        }
    }
}

fn holding(log: Option<[u8; 32]>) -> HolderLaneSettings {
    let logs: Vec<_> = log.iter().map(hex32).collect();
    HolderLaneSettings {
        logs: logs
            .iter()
            .map(|log| HeldLogSettings {
                log: log.clone(),
                hints: vec![],
                max_editions: 8,
                hold_until_ms: None,
                max_content_bytes: 1024 * 1024,
            })
            .collect(),
        relay_only: true,
        web: (!logs.is_empty()).then(|| WebSettings {
            listener: Some(HttpListenerPolicyV1::loopback(0)),
            onion: false,
            i2p: false,
            logs,
            front: None,
        }),
        ..HolderLaneSettings::default()
    }
}

async fn until(
    publisher: &ReleaseHandle,
    what: &str,
    ready: impl FnMut(&ReleaseStatus) -> bool,
) -> ReleaseStatus {
    let mut watch = publisher.watch();
    let found = tokio::time::timeout(Duration::from_secs(90), watch.wait_for(ready)).await;
    match found {
        Ok(status) => status.unwrap().clone(),
        Err(_) => panic!("{what} never came: {:?}", publisher.status()),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_published_site_is_pending_until_its_holder_confirms_and_then_outlives_it() {
    let (_server, relay) = relay().await;
    let temp = tempfile::tempdir().unwrap();
    let custody = custody(temp.path());
    let held = temp.path().join("holder");
    let holder = open_holder(&held, &custody, &relay, holding(None)).await.unwrap();
    let ticket = holder.ticket().to_owned();
    holder.close().await.unwrap();

    let keys = Arc::new(Keys {
        pair: Ed25519Keypair::from_seed([9; 32]),
        locked: AtomicBool::new(true),
    });
    let root = temp.path().join("publisher");
    let open = async || start(&root, &ticket, &relay, keys.clone()).await;
    let publisher = open().await;
    let bytes = |text: &str| site(text).encode().unwrap();
    publisher.handle().publish(bytes("First."));
    let status = until(&publisher.handle(), "a refusal", |s| s.problem.is_some()).await;
    assert_eq!((status.log, status.sequence), (None, None));
    assert_eq!(status.summary(), "replication pending: 0 of 1 holders confirmed");

    keys.locked.store(false, Ordering::SeqCst);
    let status = until(&publisher.handle(), "a signed release", |s| s.sequence == Some(0)).await;
    let log = status.log.unwrap();
    assert!(matches!(status.replication, ReplicationStatus::Pending { .. }));

    let holder: ResidentHolder = open_holder(&held, &custody, &relay, holding(Some(log)))
        .await
        .unwrap();
    assert_eq!(holder.ticket(), ticket);
    let replicated = |s: &ReleaseStatus| s.replication == ReplicationStatus::Replicated;
    until(&publisher.handle(), "the holder's confirmation", replicated).await;
    publisher.close().await.unwrap();
    let patience = Duration::from_secs(20);
    let shown = page(&holder, &log, patience, "First.").await;
    assert!(shown.is_some(), "the page outlives its publisher");

    let publisher = open().await;
    let status = until(&publisher.handle(), "a second confirmation", replicated).await;
    assert_eq!(status.sequence, Some(0), "a restart signs nothing new");
    publisher.handle().publish(bytes("First."));
    publisher.handle().publish(bytes("Second."));
    let status = until(&publisher.handle(), "the next release", |s| {
        s.sequence == Some(1) && replicated(s)
    })
    .await;
    assert_eq!(status.log, Some(log));
    let shown = page(&holder, &log, patience, "Second.").await;
    assert!(shown.is_some(), "the holder shows the newest release");
    publisher.close().await.unwrap();
    holder.close().await.unwrap();
}

async fn start(root: &Path, ticket: &str, relay: &RelayUrl, keys: Arc<Keys>) -> ReleasePublisher {
    let settings = ReleaseLaneSettings {
        holders: vec![ticket.to_owned()],
        relay_only: true,
    };
    ReleasePublisher::open(root.to_owned(), &settings, policy(relay), keys)
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn publishing_in_the_resident_signs_one_log_that_survives_a_restart() {
    let (_server, relay) = relay().await;
    let temp = tempfile::tempdir().unwrap();
    let keys = Arc::new(Keys {
        pair: Ed25519Keypair::from_seed([9; 32]),
        locked: AtomicBool::new(false),
    });
    let (_, identity) = common::open_vault(&temp.path().join("other"));
    let data = temp.path().join("data");
    let mut logs = Vec::new();
    for (sequence, text) in [(0, "First."), (1, "Second.")] {
        let mut owner = common::owner(None);
        owner.releases = Some(ReleaseLaneSettings::default());
        let profile = common::profile();
        let bind = transport::BindIps::LOOPBACK;
        let author = MeshAuthor::Resident;
        let mut resident =
            DjinnResident::open(&identity, &data, &profile, owner, author, bind)
                .await
                .unwrap();
        let publish = async |resident: &DjinnResident, text: &str| {
            let service = resident.published_site();
            let policy = GeminiListenerPolicyV1::default();
            service.lock().await.publish(site(text), policy).await.unwrap();
        };
        if sequence == 0 {
            publish(&resident, text).await;
        }
        let lane = resident
            .open_releases(&data, policy(&relay), keys.clone())
            .await;
        let handle = match lane {
            ReleaseLane::Open(publisher) => publisher.handle(),
            ReleaseLane::Unavailable(reason) => panic!("{reason}"),
            ReleaseLane::Off => panic!("releases off"),
        };
        if sequence == 1 {
            publish(&resident, text).await;
        }
        let status = until(&handle, "a release", |s| s.sequence == Some(sequence)).await;
        assert_eq!(status.summary(), "no holders configured");
        assert_eq!(status.snapshot_digest, Some(site(text).digest().unwrap()));
        logs.push(status.log.unwrap());
        resident.shutdown().await.unwrap();
    }
        assert_eq!(logs[0], logs[1]);

    #[cfg(not(feature = "i2p"))]
    {
        let settings = ReleaseLaneSettings {
            holders: vec![format!("mi2p1.{}.{}.b32.i2p", "a".repeat(64), "a".repeat(52))],
            relay_only: true,
        };
        let refused = ReleasePublisher::open(
            temp.path().join("no-i2p"),
            &settings,
            policy(&relay),
            keys,
        )
        .await
        .err()
        .unwrap();
        assert!(refused.contains("no I2P"), "{refused}");
    }
}
