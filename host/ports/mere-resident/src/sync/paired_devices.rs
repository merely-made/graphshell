//! Two listed devices of one person, paired and keyed, for lane tests.
use super::listed_device::{ListedDevice, tests::custody_for};
use super::personal_sync_host::{PersonalSyncHost, PersonalSyncHostConfig};
use crate::test_custody::{enroll_second, list_without};
use crate::{resident_blobs::ResidentBlobCustody, reservoir_custody::ReservoirCustody};
use dramatis_resident::custody_host::ResidentCustody;
use incipit_session::personal_sync::{SyncRoster, SyncSelection};
use insigne::document::{device::DeviceDocument, persona::PersonaDocument};
use personae::{IdentityProvider, InMemoryProvider, PersonaId};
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

    /// The name this device's document goes by in its person's.
    pub fn tag(&self) -> String {
        let held = self.listed.documents().unwrap();
        let person = PersonaDocument::parse_signed(&held.persona).unwrap();
        let device = DeviceDocument::parse_signed(person.document(), &held.device).unwrap();
        device.document().tag().to_owned()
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
    /// Takes the person's newer document, which leaves `tag` out.
    pub fn without(self, identity: &InMemoryProvider, tag: &str) -> Self {
        let held = self.listed.documents().unwrap().persona;
        let newer = list_without(identity.master_keypair(), &held, tag).unwrap();
        self.custody
            .take_persona_document(self.listed.wallet(), &newer)
            .unwrap();
        self
    }

    pub async fn restart(self, identity: &InMemoryProvider, root: &Path) -> Device {
        Device::start(identity, root, self.custody, self.keys, self.listed, vec![], None).await
    }
}

/// Has `main` give `joined` its permissions, and waits until each knows of both.
pub(crate) async fn permit(main: &PersonalSyncHost, joined: &PersonalSyncHost) {
    let both = [main, joined].map(|host| host.listed_writer().unwrap().public_key());
    wait("permissions at both machines", async || {
        main.key_paired_devices().await.unwrap();
        main.give_permits(30).await.unwrap();
        joined.key_paired_devices().await.unwrap();
        [main, joined].iter().all(|host| {
            let seals = host.seals();
            let state = seals.0.read().unwrap();
            let held = |key| state.writers.permits().held_by(key).len();
            both.iter().all(|key| held(key) >= 2)
        })
    })
    .await;
}

pub(crate) async fn pair(identity: &InMemoryProvider, root: &Path) -> (Device, Device) {
    let (main, joined) = pair_unpermitted(identity, root).await;
    permit(&main.host, &joined.host).await;
    (main, joined)
}

/// Starts both devices under `root/a` and `root/b`, with one persona document naming both.
/// Only the first can give permissions.
pub(crate) async fn pair_unpermitted(
    identity: &InMemoryProvider,
    root: &Path,
) -> (Device, Device) {
    let (a, b) = (root.join("a"), root.join("b"));
    let (left_custody, left_wallet) = custody_for(&a.join("custody"), identity);
    let (right_custody, right_wallet) = custody_for(&b.join("custody"), identity);
    let persona = PersonaId::for_master(&identity.master_public_key().to_bytes());
    let person = [
        (&left_custody, left_wallet.as_path()),
        (&right_custody, right_wallet.as_path()),
    ];
    enroll_second(identity.master_keypair(), person, GRAPH).unwrap();
    let left = ListedDevice::open(left_custody.clone(), left_wallet.clone(), GRAPH).unwrap();
    let right = ListedDevice::open(right_custody.clone(), right_wallet.clone(), GRAPH).unwrap();
    let right = right.without_the_main_key();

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
