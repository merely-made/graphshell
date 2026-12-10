// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A listed device beside an older build's attested one (persona document
//! D58, D66, D85): the attested device refused at the listed one's door,
//! and an upgrading device's old seat seating its listed seat.

use std::time::Duration;

use personae::{IdentityProvider, InMemoryProvider};
use uuid::Uuid;

use super::*;
use crate::sync::listed_device::tests::listed_for;

const GRAPH: [u8; 32] = [0xc1; 32];

fn config(
    directory: &tempfile::TempDir,
    name: &str,
    roster: SyncRoster,
    tickets: Vec<String>,
) -> PersonalSyncHostConfig {
    PersonalSyncHostConfig {
        graph: GRAPH,
        store_path: directory.path().join(format!("{name}.redb")),
        roster,
        selection: SyncSelection::default(),
        peer_tickets: tickets,
        peer_hints: Vec::new(),
        paired_nodes: Vec::new(),
        relay_urls: Vec::new(),
        bind: transport::BindIps::LOOPBACK,
        mdns: None,
    }
}

async fn holds(host: &PersonalSyncHost, id: Uuid) -> bool {
    let projection = host
        .replica
        .lock()
        .await
        .projection_with(&IncipitFold)
        .await
        .unwrap();
    projection.graph.get_node_key_by_id(id).is_some()
}

async fn add(host: &PersonalSyncHost, id: Uuid, title: &str) {
    host.author(vec![PersonalGraphEvent::AddNode {
        id,
        address: format!("https://listed.test/{title}"),
        title: title.into(),
    }])
    .await
    .unwrap();
}

/// Since P5 an older build's attested device is refused at a listed
/// device's door, and its writes stay out (persona document D58, D66).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_listed_device_refuses_an_attested_one_at_its_door() {
    let directory = tempfile::tempdir().unwrap();
    let older_build: Arc<dyn IdentityProvider> = Arc::new(InMemoryProvider::from_seed([0xc2; 32]));
    let identity = InMemoryProvider::from_seed([0xca; 32]);
    let roster = SyncRoster::new([
        older_build.master_public_key().to_bytes(),
        identity.master_public_key().to_bytes(),
    ]);
    let sibling_config = config(&directory, "sibling", roster.clone(), Vec::new());
    let (custodian, device) = listed_for(&identity, &sibling_config.store_path, GRAPH);
    let sibling = PersonalSyncHost::open_listed(custodian.as_ref(), &device, sibling_config)
        .await
        .unwrap();
    let ticket = sibling.ticket().await.unwrap();
    let owner = PersonalSyncHost::open_attested(
        &older_build,
        config(&directory, "owner", roster, vec![ticket]),
    )
    .await
    .unwrap();
    assert!(sibling.is_listed() && !owner.is_listed());
    let carrier = device.carrier().unwrap().keypair().public_key().to_bytes();
    assert_eq!(
        sibling.node_id(),
        carrier,
        "the transport binds the listed carrier key"
    );

    let from_owner = Uuid::from_u128(0xc3);
    add(&owner, from_owner, "from-owner").await;
    let refused = tokio::time::timeout(Duration::from_secs(60), async {
        while sibling.sync_status().refused_at_door == 0 {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await;
    assert!(
        refused.is_ok(),
        "the attested device reached the door and was refused"
    );
    assert!(!holds(&sibling, from_owner).await);
    owner.close().await.unwrap();
    sibling.close().await.unwrap();
}

/// D85 on a sole device: its old seat seats its listed seat, which then
/// retires the old seat with a key turn and still reads what it sealed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_upgrading_sole_device_keeps_its_sealed_history() {
    let directory = tempfile::tempdir().unwrap();
    let identity = InMemoryProvider::from_seed([0xc9; 32]);
    let older_build: Arc<dyn IdentityProvider> = Arc::new(InMemoryProvider::from_seed([0xc9; 32]));
    let roster = SyncRoster::new([identity.master_public_key().to_bytes()]);
    let attested = PersonalSyncHost::open_attested(
        &older_build,
        config(&directory, "device", roster.clone(), Vec::new()),
    )
    .await
    .unwrap();
    attested.enable_encryption().await.unwrap();
    let old_seat = attested.key_group.lock().await.member();
    let sealed_before = Uuid::from_u128(0xc7);
    add(&attested, sealed_before, "sealed-before").await;
    assert!(holds(&attested, sealed_before).await);
    attested.close().await.unwrap();

    // The same persona, its custody now holding the key the old build held.
    let listed_config = config(&directory, "device", roster.clone(), Vec::new());
    let store = listed_config.store_path.clone();
    let (custodian, device) = listed_for(&identity, &store, GRAPH);
    let listed = PersonalSyncHost::open_listed(custodian.as_ref(), &device, listed_config)
        .await
        .unwrap();
    assert!(!listed.is_keyed().await, "a new seat holds no key yet");
    let mine = listed.key_group.lock().await.member();
    let mut members = Vec::new();
    for _ in 0..50 {
        listed.key_paired_devices().await.unwrap();
        members = listed.key_group_members().await.unwrap();
        if listed.is_keyed().await && !members.contains(&old_seat) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        listed.is_keyed().await,
        "the old seat seated the listed one"
    );
    assert_eq!(members, vec![mine], "and was removed with a key turn");
    assert!(
        holds(&listed, sealed_before).await,
        "sealed history stays readable"
    );
    let sealed_after = Uuid::from_u128(0xc8);
    add(&listed, sealed_after, "sealed-after").await;
    assert!(holds(&listed, sealed_after).await);
    assert!(
        store.with_extension("keys").is_dir(),
        "the old state is kept"
    );
    listed.close().await.unwrap();

    // Reopened, its listed seat holds the key and the old state stays shut.
    let reopened = PersonalSyncHost::open_listed(
        custodian.as_ref(),
        &device,
        config(&directory, "device", roster, Vec::new()),
    )
    .await
    .unwrap();
    assert!(reopened.is_keyed().await);
    assert!(reopened.retiring.lock().await.is_none());
    reopened.close().await.unwrap();
}
