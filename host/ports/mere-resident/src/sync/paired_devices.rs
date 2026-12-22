//! Two listed devices of one person, paired and keyed, for lane tests.
use super::listed_device::{ListedDevice, tests::custody_for};
use super::personal_sync_host::{PersonalSyncHost, PersonalSyncHostConfig};
use crate::{resident_blobs::ResidentBlobCustody, reservoir_custody::ReservoirCustody};
use castellan::custody::wallet::{load_persona_epoch_bridge, save_persona_epoch_bridge};
use dramatis_resident::custody_host::ResidentCustody;
use incipit_session::personal_sync::{SyncRoster, SyncSelection};
use insigne::document::persona::PersonaDocument;
use personae::{IdentityProvider, InMemoryProvider, PersonaId};
use sporran::wallet_store::{load_persona_wallet, save_persona_wallet};
use std::{net::Ipv4Addr, path::Path, sync::Arc, time::Duration};

pub(crate) const GRAPH: [u8; 32] = [0x59; 32];

pub(crate) struct Device {
    pub host: Arc<PersonalSyncHost>,
    pub custody: Arc<dyn ResidentCustody>,
    pub keys: ReservoirCustody,
    pub blobs: ResidentBlobCustody,
    listed: ListedDevice,
}

pub(crate) async fn wait(stage: &str, mut ready: impl AsyncFnMut() -> bool) {
    tokio::time::timeout(Duration::from_secs(35), async {
        while !ready().await {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("paired devices did not converge: {stage}"));
}

impl Device {
    pub(super) async fn start(
        identity: &InMemoryProvider,
        root: &Path,
        custody: Arc<dyn ResidentCustody>,
        keys: ReservoirCustody,
        listed: ListedDevice,
        peer_tickets: Vec<String>,
        lan: Option<Ipv4Addr>,
    ) -> Self {
        let blobs = ResidentBlobCustody::open(root, &Default::default())
            .await
            .unwrap();
        let config = PersonalSyncHostConfig {
            graph: GRAPH,
            store_path: root.join("sync.redb"),
            roster: SyncRoster::new([identity.master_public_key().to_bytes()]),
            selection: SyncSelection::default(),
            peer_tickets,
            peer_hints: Vec::new(),
            paired_nodes: Vec::new(),
            relay_urls: Vec::new(),
            bind: transport::BindIps {
                v4: lan.unwrap_or(Ipv4Addr::LOCALHOST),
                ..transport::BindIps::LOOPBACK
            },
            mdns: None,
        };
        let (store, reads, person) = (blobs.blobs(), blobs.authorizer(), custody.as_ref());
        let host = if lan.is_some() {
            let shared = Some((store, reads));
            PersonalSyncHost::open_listed_lan_for_test(person, &listed, config, shared).await
        } else {
            PersonalSyncHost::open_listed_with_blob_custody(person, &listed, config, store, reads)
                .await
        }
        .unwrap();
        Self {
            host: Arc::new(host),
            custody,
            keys,
            blobs,
            listed,
        }
    }

    pub async fn stop(self) -> Stopped {
        Arc::try_unwrap(self.host).ok().unwrap().close().await.unwrap();
        self.blobs.shutdown().await.unwrap();
        Stopped {
            custody: self.custody,
            keys: self.keys,
            listed: self.listed,
        }
    }
}

pub(crate) struct Stopped {
    custody: Arc<dyn ResidentCustody>,
    keys: ReservoirCustody,
    listed: ListedDevice,
}

impl Stopped {
    pub async fn restart(self, identity: &InMemoryProvider, root: &Path) -> Device {
        Device::start(identity, root, self.custody, self.keys, self.listed, vec![], None).await
    }
}

/// One persona document, signed by the person, naming the devices of both.
pub(super) fn list_both(identity: &InMemoryProvider, left: &str, right: &str) -> String {
    let left = PersonaDocument::parse_signed(left).unwrap();
    let right = PersonaDocument::parse_signed(right).unwrap();
    let created = djinn_custodian::wallet::documents::system_clock(Some(
        left.created().max(right.created()),
    ))
    .unwrap();
    let mut listing = left.into_document();
    for (tag, key) in right.document().devices() {
        listing = listing.with_device(tag, *key).unwrap();
    }
    let merged = listing
        .sign(&created, |bytes| {
            Ok::<_, std::convert::Infallible>(identity.master_keypair().sign(bytes).to_bytes())
        })
        .unwrap();
    serde_json::Value::Object(merged).to_string()
}

/// Starts both devices under `root/a` and `root/b`, with one persona document naming both.
pub(crate) async fn pair(identity: &InMemoryProvider, root: &Path) -> (Device, Device) {
    let (a, b) = (root.join("a"), root.join("b"));
    let (left_custody, left_wallet) = custody_for(&a.join("custody"), identity);
    let (right_custody, right_wallet) = custody_for(&b.join("custody"), identity);
    // Enrollment gives a person's second device the same persona wallet and epoch.
    let persona = PersonaId::for_master(&identity.master_public_key().to_bytes());
    let epoch = load_persona_epoch_bridge(&left_wallet, persona).unwrap().unwrap();
    save_persona_epoch_bridge(&right_wallet, &epoch).unwrap();
    let wallet = load_persona_wallet(&left_wallet, persona).unwrap().unwrap();
    save_persona_wallet(&right_wallet, &wallet).unwrap();
    let left = ListedDevice::open(left_custody.clone(), left_wallet.clone(), GRAPH).unwrap();
    let right = ListedDevice::open(right_custody.clone(), right_wallet.clone(), GRAPH).unwrap();
    let merged = list_both(
        identity,
        &left.documents().unwrap().persona,
        &right.documents().unwrap().persona,
    );
    left_custody.take_persona_document(&left_wallet, &merged).unwrap();
    right_custody.take_persona_document(&right_wallet, &merged).unwrap();

    let left_keys = ReservoirCustody::new(left_custody.clone(), left_wallet, persona);
    let right_keys = ReservoirCustody::new(right_custody.clone(), right_wallet, persona);
    let left = Device::start(identity, &a, left_custody, left_keys, left, vec![], None).await;
    let ticket = left.host.ticket().await.unwrap();
    let right = Device::start(identity, &b, right_custody, right_keys, right, vec![ticket], None).await;
    assert_ne!(left.host.node_id(), right.host.node_id());
    left.host.pair_node(right.host.node_id()).await.unwrap();
    right.host.pair_node(left.host.node_id()).await.unwrap();
    left.host.enable_encryption().await.unwrap();
    wait("device key agreement", async || {
        left.host.key_paired_devices().await.unwrap();
        right.host.key_paired_devices().await.unwrap();
        left.host.is_keyed().await && right.host.is_keyed().await
    })
    .await;
    (left, right)
}
