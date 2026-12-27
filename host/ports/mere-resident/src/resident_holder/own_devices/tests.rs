use std::path::Path;

use murm_resolve::{LogAddress, P2pandaAdapter, Resolver, release_alpn};
use murm_sync::IrohOverlay;
use murm_sync::overlay::HostPolicy;
use personae::{DeviceKeyProvider, InMemoryDeviceKeys, InMemoryProvider, PersonaId};
use stickleback::edition::{
    ContentRef, EditionBody, EditionId, EditionKind, EditionLimits, EditionWriter, Provenance,
    SigningKey, edition_topic, verify_edition_chain,
};
use transport::content::HeldContent;
use transport::{BindIps, IrohTransport};

use super::super::{HOLDER_LABEL, HolderLaneSettings, ResidentHolder};
use super::paired::{leave_with_each, read_from};
use super::*;
use crate::sync::paired_devices::pair;

mod browser;

const PATIENCE: Duration = Duration::from_secs(40);

fn clip(bytes: usize) -> (EditionChain, Arc<HeldContent>) {
    let signer = SigningKey::generate();
    let content = Arc::new(HeldContent::new(vec![7; bytes]));
    let body = EditionBody {
        kind: EditionKind::Site,
        content: ContentRef::Snapshot {
            digest: EditionId(content.digest()),
        },
        provenance: Provenance {
            source: "own-devices-test".into(),
            created_ms: 1,
        },
        fork_of: None,
        hints: vec![],
        sealed: None,
    };
    let edition = EditionWriter::new(signer.clone()).append(&body).unwrap();
    let key = signer.verifying_key();
    let chain = verify_edition_chain(key.as_bytes(), &[edition], EditionLimits::default());
    (chain.unwrap(), content)
}

async fn open(root: &Path, own_devices: OwnDeviceSettings) -> ResidentHolder {
    let settings = HolderLaneSettings {
        own_devices,
        ..HolderLaneSettings::default()
    };
    let policy = HostPolicy {
        mdns: None,
        relay_urls: Vec::new(),
        bind: BindIps::LOOPBACK,
    };
    let persona = PersonaId::for_master(&[5; 32]);
    let keys = InMemoryDeviceKeys::from_seed([5; 32]);
    let key = keys.device_carrier(persona, HOLDER_LABEL).unwrap();
    ResidentHolder::open(root.join("holder"), key, &settings, policy)
        .await
        .unwrap()
}

async fn stranger_reads(holder: &ResidentHolder, log: [u8; 32], patience: Duration) -> bool {
    let seed = *SigningKey::generate().as_bytes();
    let carrier = IrohTransport::builder_from_seed_ref(&seed)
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
    let topic = *edition_topic(&log).as_bytes();
    overlay
        .set_topics(overlay.local_peer_id(), &[topic])
        .await
        .unwrap();
    overlay.add_peer_ticket(holder.ticket()).await.unwrap();
    let resolver = Resolver::new().with(P2pandaAdapter::new(overlay));
    let address = LogAddress::new(log, "");
    tokio::time::timeout(patience, async {
        while resolver.resolve(&address, &[]).await.is_err() {
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    })
    .await
    .is_ok()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_paired_device_leaves_a_clip_that_others_read_until_it_is_unpaired() {
    let temp = tempfile::tempdir().unwrap();
    let person = InMemoryProvider::from_seed([44; 32]);
    let (laptop, desk) = pair(&person, temp.path()).await;
    let desk_id = desk.host.node_id();
    let limits = OwnDeviceSettings {
        max_logs: 2,
        max_log_bytes: 64 * 1024,
        ..OwnDeviceSettings::default()
    };
    let (kept, late, big) = (clip(9000), clip(100), clip(65 * 1024));

    let work = tokio::task::LocalSet::new();
    work.run_until(async {
        let leave = async |(chain, content): &(EditionChain, Arc<HeldContent>)| {
            let left = leave_with(&laptop.host, desk_id, chain, content.clone());
            tokio::time::timeout(PATIENCE, left).await.unwrap()
        };
        let refused = leave(&kept).await.unwrap_err();
        assert!(refused.contains("does not keep clips"), "{refused}");

        let holder = open(temp.path(), limits.clone()).await;
        let receiving = tokio::spawn(holder.receive_from(desk.host.clone()).unwrap());
        let named = vec![
            (desk_id, "Desk".to_owned()),
            ([9; 32], "Unpaired".to_owned()),
        ];
        let each = leave_with_each(&laptop.host, named, &kept.0, kept.1.clone());
        assert_eq!(each.await.unwrap(), ["Desk"]);
        assert!(stranger_reads(&holder, *kept.0.key(), PATIENCE).await);
        let (log, pin) = (*kept.0.key(), Some(kept.0.head().id.0));
        let back = read_from(&laptop.host, None, vec![desk_id], log, pin).await;
        assert_eq!(back.unwrap().1, vec![7; 9000]);
        let here = holder.held_here();
        let back = read_from(&desk.host, here.as_ref(), Vec::new(), log, None).await;
        assert_eq!(back.unwrap().1, vec![7; 9000]);
        let missing = read_from(&laptop.host, None, vec![desk_id], *big.0.key(), None).await;
        assert!(missing.unwrap_err().contains("answered has it"));
        let refused = leave(&big).await.unwrap_err();
        assert!(refused.contains("too large"), "{refused}");
        holder.close().await.unwrap();
        tokio::time::timeout(PATIENCE, receiving)
            .await
            .unwrap()
            .unwrap();

        let holder = open(temp.path(), limits.clone()).await;
        assert!(
            stranger_reads(&holder, *kept.0.key(), PATIENCE).await,
            "kept over a restart"
        );
        let receiving = tokio::spawn(holder.receive_from(desk.host.clone()).unwrap());
        desk.host.unpair_node(laptop.host.node_id()).await.unwrap();
        assert!(leave(&late).await.is_err());
        assert!(!stranger_reads(&holder, *late.0.key(), Duration::from_secs(5)).await);
        holder.close().await.unwrap();
        tokio::time::timeout(PATIENCE, receiving)
            .await
            .unwrap()
            .unwrap();

        let off = OwnDeviceSettings {
            max_logs: 0,
            ..limits
        };
        let holder = open(temp.path(), off).await;
        assert!(holder.receive_from(desk.host.clone()).is_none());
        assert!(!stranger_reads(&holder, *kept.0.key(), Duration::from_secs(5)).await);
        holder.close().await.unwrap();
    })
    .await;
    laptop.stop().await;
    desk.stop().await;
}
