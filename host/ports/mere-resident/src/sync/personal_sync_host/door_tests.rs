// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The graph's door takes the roster as it stands (persona document D57,
//! D64): a persona the roster does not admit gets no session, and one
//! admitted while the host runs gets in without a restart.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use personae::{IdentityProvider, InMemoryProvider};
use uuid::Uuid;

use super::*;

const GRAPH: [u8; 32] = [0x91; 32];

async fn host(
    directory: &tempfile::TempDir,
    identity: &InMemoryProvider,
    roster: SyncRoster,
    tickets: Vec<String>,
) -> PersonalSyncHost {
    PersonalSyncHost::open_for(
        identity,
        PersonalSyncHostConfig {
            graph: GRAPH,
            store_path: directory.path().join(format!("{}.redb", hex(&root(identity)))),
            roster,
            selection: SyncSelection::default(),
            peer_tickets: tickets,
            peer_hints: Vec::new(),
            paired_nodes: Vec::new(),
            relay_urls: Vec::new(),
            bind: transport::BindIps::LOOPBACK,
            mdns: None,
        },
    )
    .await
    .unwrap()
}

fn root(identity: &InMemoryProvider) -> [u8; 32] {
    identity.master_public_key().to_bytes()
}

async fn holds(host: &PersonalSyncHost, id: Uuid) -> bool {
    let projection = host.replica.lock().await.projection_with(&IncipitFold).await.unwrap();
    projection.graph.get_node_key_by_id(id).is_some()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_persona_admitted_while_running_gets_past_the_door() {
    let directory = tempfile::tempdir().unwrap();
    let (owner, guest) = (InMemoryProvider::from_seed([0x92; 32]), InMemoryProvider::from_seed([0x93; 32]));
    let both = SyncRoster::new([root(&owner), root(&guest)]);
    let first = host(&directory, &owner, SyncRoster::new([root(&owner)]), Vec::new()).await;
    let ticket = first.ticket().await.unwrap();
    let second = host(&directory, &guest, both.clone(), vec![ticket]).await;
    let node = Uuid::from_u128(0x94);
    second
        .author(vec![PersonalGraphEvent::AddNode {
            id: node,
            address: "https://door.test/".into(),
            title: "Behind the door".into(),
        }])
        .await
        .unwrap();

    // Refused at the door, so nothing arrives, though the guest dials.
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(!holds(&first, node).await);
    assert!(first.sync_status().refused_at_door > 0, "the guest reached the door and was refused");

    // Admitted while running: the next session carries the node.
    let told = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&told);
    first.follow(move || {
        counted.fetch_add(1, Ordering::SeqCst);
        true
    });
    let mut changes = first.roster_changes();
    first.set_roster(both.clone()).await;
    assert!(changes.has_changed().unwrap());
    assert_eq!(*changes.borrow_and_update(), both);
    assert_eq!(told.load(Ordering::SeqCst), 1, "a sibling lane is told once");
    first.set_roster(both).await;
    assert_eq!(told.load(Ordering::SeqCst), 1, "the same roster tells nobody");
    tokio::time::timeout(Duration::from_secs(90), async {
        while !holds(&first, node).await {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await
    .expect("the admitted guest's node arrives");
    first.close().await.unwrap();
    second.close().await.unwrap();
}
