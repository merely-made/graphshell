// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use castellan::authority::PersonaeHost;
use castellan::custody::{IdentityStorage, IdentityVault, Profile, SealedProfileStorage};
use dramatis::view::VaultProtectionView;
use personae::{Ed25519Keypair, Ed25519PublicKey, Ed25519Signature, InMemoryProvider, ProfileId};

use super::*;

const GRAPH: [u8; 32] = [0xa1; 32];

/// An in-process custody host and its wallet under `root`, nothing published.
pub(crate) fn custody(root: &Path) -> (Arc<dyn ResidentCustody>, PathBuf) {
    let master = Ed25519Keypair::from_seed([0xa2; 32]);
    let chain = personae::carry::PersonaChainRoot(master.public_key().to_bytes());
    let wallet = root.join("wallet");
    castellan::custody::os_kek::install_memory_os_kek(&wallet);
    castellan::custody::wallet::ensure_wallet_state(&wallet, chain, "listed test").unwrap();
    let profile = Profile::new(ProfileId("listed".into()), "Listed", master);
    // Sealed, with a passphrase, so the vault can lock.
    let storage = SealedProfileStorage::open_with_key(root.join("vault"), [0xa4; 32]);
    storage
        .enroll_passphrase(b"listed test passphrase")
        .unwrap();
    storage.save_profile(&profile).unwrap();
    let host: Arc<dyn ResidentCustody> = Arc::new(PersonaeHost::new(
        IdentityVault::with_profile(storage, profile),
        None,
        VaultProtectionView::OsProtected,
    ));
    mint_device(&host, &wallet);
    (host, wallet)
}

/// Custody mints this machine's device identity, publishing nothing, as a
/// device named once in Knot or pairing has one.
pub(crate) fn mint_device(host: &Arc<dyn ResidentCustody>, wallet: &Path) {
    let persona = PersonaId::for_master(&host.master_public_key().to_bytes());
    host.device_carrier_key(wallet, persona, Some("test device"), b"mint")
        .unwrap();
}

/// Custody for the persona `identity` holds, in process under `root`, with
/// no passphrase; one per `root` in this process, so a host reopened over
/// the same store finds the same custody.
pub(crate) fn custody_for(
    root: &Path,
    identity: &InMemoryProvider,
) -> (Arc<dyn ResidentCustody>, PathBuf) {
    type Held = Mutex<HashMap<PathBuf, (Arc<dyn ResidentCustody>, PathBuf)>>;
    static HELD: OnceLock<Held> = OnceLock::new();
    let mut held = HELD.get_or_init(Held::default).lock().unwrap();
    let made = held.entry(root.to_path_buf()).or_insert_with(|| {
        let master = Ed25519Keypair::from_seed(identity.master_keypair().to_seed());
        let chain = personae::carry::PersonaChainRoot(master.public_key().to_bytes());
        let wallet = root.join("wallet");
        castellan::custody::os_kek::install_memory_os_kek(&wallet);
        castellan::custody::wallet::ensure_wallet_state(&wallet, chain, "listed test").unwrap();
        let profile = Profile::new(ProfileId("listed".into()), "Listed", master);
        let storage = SealedProfileStorage::open_with_key(root.join("vault"), [0xa4; 32]);
        storage.save_profile(&profile).unwrap();
        let host: Arc<dyn ResidentCustody> = Arc::new(PersonaeHost::new(
            IdentityVault::with_profile(storage, profile),
            None,
            VaultProtectionView::OsProtected,
        ));
        mint_device(&host, &wallet);
        (host, wallet)
    });
    made.clone()
}

/// `identity`'s persona as a listed device of `graph`, its custody beside
/// the store at `store_path` (persona document D58).
pub(crate) fn listed_for(
    identity: &InMemoryProvider,
    store_path: &Path,
    graph: [u8; 32],
) -> (Arc<dyn ResidentCustody>, ListedDevice) {
    let (custody, wallet) = custody_for(&store_path.with_extension("custody"), identity);
    let device = ListedDevice::open(Arc::clone(&custody), wallet, graph).unwrap();
    (custody, device)
}

/// Custody holds the persona's documents once this device publishes any.
pub(crate) fn publish_elsewhere(host: &Arc<dyn ResidentCustody>, wallet: &Path) {
    let master = host.master_public_key().to_bytes();
    let entry = DeviceEntry {
        label: "mesh".into(),
        author: true,
        carrier: true,
        agree: false,
        services: Vec::new(),
    };
    host.publish_device_entries(
        wallet,
        PersonaId::for_master(&master),
        Some("test device"),
        &[entry],
    )
    .unwrap();
}

/// Since P5 a graph opens listed with no documents held: its entries are
/// published, which makes the persona's document too (persona document D58).
#[test]
fn a_graph_opens_listed_and_publishes_its_entries_when_none_are_held() {
    let root = tempfile::tempdir().unwrap();
    let (host, wallet) = custody(root.path());
    let held = |host: &Arc<dyn ResidentCustody>| {
        let master = host.master_public_key().to_bytes();
        host.documents(&wallet, Some(PersonaId::for_master(&master)))
            .unwrap()
            .persona
    };
    assert!(held(&host).is_none(), "nothing published yet");
    let device = ListedDevice::open(host.clone(), wallet.clone(), GRAPH).unwrap();
    assert!(held(&host).is_some(), "opening published the persona's document");
    assert_eq!(device.master(), host.master_public_key().to_bytes());

    // The documents list this graph's author and carrier keys (D72).
    let presented = device.documents().unwrap();
    let persona = PersonaDocument::parse_signed(&presented.persona).unwrap();
    let listed = DeviceDocument::parse_signed(persona.document(), &presented.device).unwrap();
    let key = |role| *listed.document().keys(role).get(device.label()).unwrap();
    let carrier = device.carrier().unwrap().public_key().to_bytes();
    assert_eq!(key(Role::Carrier), carrier);
    let writer = device.writer().unwrap();
    assert_eq!(writer.public_key(), key(Role::Author));
    assert_eq!(writer.persona(), Some(device.master()));
    let signature = writer.sign(b"op").unwrap();
    let author = Ed25519PublicKey::from_bytes(&key(Role::Author)).unwrap();
    assert!(author.verify(b"op", &Ed25519Signature::from_bytes(&signature)));
    assert_ne!(carrier, key(Role::Author));

    // Asking again publishes nothing new.
    assert_eq!(device.documents().unwrap(), presented);
}

#[test]
fn a_listed_graph_stops_when_custody_refuses() {
    let root = tempfile::tempdir().unwrap();
    let (host, wallet) = custody(root.path());
    publish_elsewhere(&host, &wallet);
    ListedDevice::open(host.clone(), wallet.clone(), GRAPH).unwrap();
    host.lock_vault().unwrap();
    let refused = ListedDevice::open(host, wallet, GRAPH);
    assert!(
        matches!(refused, Err(ListedError::Keys(IdentityError::Locked))),
        "{:?}",
        refused.err()
    );
}

#[test]
fn each_graph_has_its_own_label_and_keys() {
    let root = tempfile::tempdir().unwrap();
    let (host, wallet) = custody(root.path());
    publish_elsewhere(&host, &wallet);
    let open = |graph: [u8; 32]| ListedDevice::open(host.clone(), wallet.clone(), graph).unwrap();
    let (first, second) = (open(GRAPH), open([0xa3; 32]));
    assert_ne!(first.label(), second.label());
    let carrier = |device: &ListedDevice| device.carrier().unwrap().public_key().to_bytes();
    assert_ne!(carrier(&first), carrier(&second));
    assert_ne!(
        first.writer().unwrap().public_key(),
        second.writer().unwrap().public_key()
    );
    assert_ne!(
        first.agreement().unwrap().public_key(),
        second.agreement().unwrap().public_key()
    );
}

impl crate::sync::personal_sync_host::PersonalSyncHost {
    /// A listed host for `identity`'s persona, its custody in process beside
    /// the store: how a test opens one since P5 (persona document D58).
    pub(crate) async fn open_for(
        identity: &InMemoryProvider,
        config: crate::sync::personal_sync_host::PersonalSyncHostConfig,
    ) -> Result<Self, crate::sync::personal_sync_host::PersonalSyncHostError> {
        let (custody, device) = listed_for(identity, &config.store_path, config.graph);
        Self::open_listed(custody.as_ref(), &device, config).await
    }

    /// [`Self::open_for`] against a shared physical blob store.
    pub(crate) async fn open_for_with_blob_custody(
        identity: &InMemoryProvider,
        config: crate::sync::personal_sync_host::PersonalSyncHostConfig,
        blobs: Arc<transport::BlobStore>,
        authority: transport::BlobReadAuthorizer,
    ) -> Result<Self, crate::sync::personal_sync_host::PersonalSyncHostError> {
        let (custody, device) = listed_for(identity, &config.store_path, config.graph);
        Self::open_listed_with_blob_custody(custody.as_ref(), &device, config, blobs, authority)
            .await
    }
}
