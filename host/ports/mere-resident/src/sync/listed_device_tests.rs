// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use std::path::{Path, PathBuf};

use castellan::authority::PersonaeHost;
use castellan::custody::{IdentityStorage, IdentityVault, Profile, SealedProfileStorage};
use dramatis::view::VaultProtectionView;
use personae::{Ed25519Keypair, Ed25519PublicKey, Ed25519Signature, ProfileId};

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
    let host = PersonaeHost::new(
        IdentityVault::with_profile(storage, profile),
        None,
        VaultProtectionView::OsProtected,
    );
    (Arc::new(host), wallet)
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

#[test]
fn a_graph_opens_attested_until_custody_holds_its_persona_then_listed() {
    let root = tempfile::tempdir().unwrap();
    let (host, wallet) = custody(root.path());
    let store = root.path().join("graph.redb");
    let opened = ListedDevice::open(host.clone(), wallet.clone(), GRAPH, &store).unwrap();
    assert!(opened.is_none(), "no documents: attested, as today");
    assert!(!listed_marker(&store).exists());

    publish_elsewhere(&host, &wallet);
    let device = ListedDevice::open(host.clone(), wallet.clone(), GRAPH, &store)
        .unwrap()
        .expect("custody holds the persona: listed");
    assert!(listed_marker(&store).is_file());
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
fn a_listed_graph_stays_listed_and_stops_when_custody_refuses() {
    let root = tempfile::tempdir().unwrap();
    let (host, wallet) = custody(root.path());
    let store = root.path().join("graph.redb");
    publish_elsewhere(&host, &wallet);
    assert!(
        ListedDevice::open(host.clone(), wallet.clone(), GRAPH, &store)
            .unwrap()
            .is_some()
    );
    host.lock_vault().unwrap();
    let refused = ListedDevice::open(host, wallet, GRAPH, &store);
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
    let open = |graph: [u8; 32], name: &str| {
        ListedDevice::open(host.clone(), wallet.clone(), graph, &root.path().join(name))
            .unwrap()
            .unwrap()
    };
    let (first, second) = (open(GRAPH, "first.redb"), open([0xa3; 32], "second.redb"));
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
