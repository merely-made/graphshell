// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A listed device beside an attested one on one graph (persona document
//! D72, D73, D78, D84): each past the other's door, each other's writes
//! admitted, and the listed device keyed off the lane.

use std::time::Duration;

use personae::{IdentityProvider, InMemoryProvider};
use uuid::Uuid;

use super::*;
use crate::sync::listed_device::tests::{custody, publish_elsewhere};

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

async fn arrives(host: &PersonalSyncHost, id: Uuid, what: &str) {
    tokio::time::timeout(Duration::from_secs(90), async {
        while !holds(host, id).await {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("{what} arrives"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_listed_device_syncs_and_is_keyed_beside_an_attested_one() {
    let directory = tempfile::tempdir().unwrap();
    let owner_identity = InMemoryProvider::from_seed([0xc2; 32]);
    let (custodian, wallet) = custody(&directory.path().join("custody"));
    publish_elsewhere(&custodian, &wallet);
    let persona = custodian.master_public_key().to_bytes();
    let roster = SyncRoster::new([owner_identity.master_public_key().to_bytes(), persona]);

    let owner = PersonalSyncHost::open(
        &owner_identity,
        config(&directory, "owner", roster.clone(), Vec::new()),
    )
    .await
    .unwrap();
    let ticket = owner.ticket().await.unwrap();
    let sibling_config = config(&directory, "sibling", roster, vec![ticket]);
    let device = ListedDevice::open(custodian.clone(), wallet, GRAPH, &sibling_config.store_path)
        .unwrap()
        .expect("custody holds the persona's documents");
    let sibling = PersonalSyncHost::open_listed(custodian.as_ref(), &device, sibling_config)
        .await
        .unwrap();
    assert!(sibling.is_listed() && !owner.is_listed());
    let carrier = device.carrier().unwrap().keypair().public_key().to_bytes();
    assert_eq!(
        sibling.node_id(),
        carrier,
        "the transport binds the listed carrier key"
    );
    owner.pair_node(sibling.node_id()).await.unwrap();

    // Past each other's door, each admits the other's writes.
    let (from_owner, from_sibling) = (Uuid::from_u128(0xc3), Uuid::from_u128(0xc4));
    add(&owner, from_owner, "from-owner").await;
    add(&sibling, from_sibling, "from-sibling").await;
    arrives(&sibling, from_owner, "the attested owner's node").await;
    arrives(&owner, from_sibling, "the listed sibling's node").await;

    // Admitted as a reader, the listed seat is seated off the lane alone.
    owner.enable_encryption().await.unwrap();
    owner.admit_reader(persona, "listed sibling").await.unwrap();
    let mut keyed = false;
    for _ in 0..150 {
        owner.key_paired_devices().await.unwrap();
        sibling.key_paired_devices().await.unwrap();
        keyed = sibling.is_keyed().await;
        if keyed {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    assert!(keyed, "the listed sibling was keyed");

    // Sealed both ways.
    let (sealed_out, sealed_back) = (Uuid::from_u128(0xc5), Uuid::from_u128(0xc6));
    add(&owner, sealed_out, "sealed-out").await;
    arrives(&sibling, sealed_out, "the owner's sealed node").await;
    add(&sibling, sealed_back, "sealed-back").await;
    arrives(&owner, sealed_back, "the listed sibling's sealed node").await;
    owner.close().await.unwrap();
    sibling.close().await.unwrap();
}

/// D85 on a sole device: its old seat seats its listed seat, which then
/// retires the old seat with a key turn and still reads what it sealed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_upgrading_sole_device_keeps_its_sealed_history() {
    let directory = tempfile::tempdir().unwrap();
    let (custodian, wallet) = custody(&directory.path().join("custody"));
    let roster = SyncRoster::new([custodian.master_public_key().to_bytes()]);
    let attested = PersonalSyncHost::open(
        custodian.as_ref(),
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

    publish_elsewhere(&custodian, &wallet);
    let listed_config = config(&directory, "device", roster, Vec::new());
    let store = listed_config.store_path.clone();
    let device = ListedDevice::open(custodian.clone(), wallet.clone(), GRAPH, &store)
        .unwrap()
        .expect("custody holds the persona's documents");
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

    // Reopened, it stays listed and the old state is not opened again.
    let reopened = ListedDevice::open(custodian.clone(), wallet, GRAPH, &store);
    assert!(matches!(reopened, Ok(Some(_))), "{:?}", reopened.err());
}
