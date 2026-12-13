// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! Opt-in two-machine M4/M5 run. The controller exchanges public identities,
//! a fresh graph id and the owner's ticket, then handles barriers. All domain
//! bytes, group keys and recording bodies travel only over the paired lanes.

use super::*;
use crate::sync::personal_sync_host::PersonalSyncHostConfig;
use incipit_session::personal_sync::{SyncRoster, SyncSelection};
use kernel::graph::AttributedDelta;
use pandect::Author;
use personae::{IdentityProvider, InMemoryProvider};

fn send(label: &str, value: impl serde::Serialize) {
    use std::io::Write;
    println!(
        "MERE-FLEET {label} {}",
        serde_json::to_string(&value).unwrap()
    );
    std::io::stdout().flush().unwrap();
}

fn receive<T: serde::de::DeserializeOwned>() -> T {
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).unwrap();
    serde_json::from_str(&line).expect("controller reply")
}

fn barrier(label: &str) {
    send(label, ());
    assert_eq!(receive::<String>(), label);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 3)]
#[ignore = "requires two isolated hosts and the domain fleet controller"]
async fn paired_domain_peer() {
    let owner = match std::env::var("MERE_FLEET_ROLE").as_deref() {
        Ok("owner") => true,
        Ok("reader") => false,
        _ => panic!("use the domain fleet controller"),
    };
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let mut seed = [0u8; 32];
    use std::io::Read;
    std::fs::File::open("/dev/urandom")
        .unwrap()
        .read_exact(&mut seed)
        .unwrap();
    let identity = InMemoryProvider::from_seed(seed);
    let master = identity.master_public_key().to_bytes();
    send("root", master);
    let (graph, other, tickets): ([u8; 32], [u8; 32], Vec<String>) = receive();
    assert_ne!(master, other);
    let blobs = crate::resident_blobs::ResidentBlobCustody::open(
        &dir.join("content"),
        &crate::settings::ResidentContentSettings {
            gc_interval_seconds: 1,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let host = Arc::new(
        PersonalSyncHost::open_for_with_blob_custody(
            &identity,
            PersonalSyncHostConfig {
                graph,
                store_path: dir.join("peer.redb"),
                roster: SyncRoster::new([master, other]),
                selection: SyncSelection::default(),
                peer_tickets: tickets,
                peer_hints: Vec::new(),
                paired_nodes: Vec::new(),
                relay_urls: Vec::new(),
                bind: transport::BindIps::WILDCARD,
                mdns: None,
            },
            blobs.blobs(),
            blobs.authorizer(),
        )
        .await
        .unwrap(),
    );
    send("ticket", (host.node_id(), host.ticket().await.unwrap()));
    let peer: [u8; 32] = receive();
    host.pair_node(peer).await.unwrap();
    assert!(!host.is_keyed().await);
    barrier("paired");
    if owner {
        host.enable_encryption().await.unwrap();
        host.admit_reader(other, "reader").await.unwrap();
    }
    let pause = Duration::from_millis(150);
    tokio::time::timeout(Duration::from_secs(90), async {
        if owner {
            while host.key_paired_devices().await.unwrap() == 0 {
                tokio::time::sleep(pause).await;
            }
        }
        while !host.is_keyed().await {
            host.key_paired_devices().await.unwrap();
            tokio::time::sleep(pause).await;
        }
    })
    .await
    .expect("paired reader receives the graph epoch");
    barrier("keyed");
    let custodian = custodian_fixture::TestCustodian::start(
        "paired domain fixture",
        &[("local", seed)],
        djinn_custodian::policy::djinn_grants("none", "none"),
    );
    let writer = custodian.remote();
    writer
        .unlock_with_passphrase(custodian.passphrase.as_bytes())
        .unwrap();
    let (routes, reservoir, _, _catalog) = enrolled(&dir.join("reservoir"), None, 2).await;
    let routes = routes
        .with_domain_transport(Some(host.clone()), writer.clone())
        .with_domain_blobs(blobs);
    let replica = routes
        .replicate_domain(&reservoir, "music", host.clone(), writer)
        .await
        .unwrap();
    let cache = DomainMediaCache::open(&dir.join("cache.redb"), 2 * 1024 * 1024)
        .await
        .unwrap();
    let take: Vec<u8> = (0..600_000u32).map(|i| i.wrapping_mul(139) as u8).collect();
    let node = Uuid::from_u128(421);
    let attributed = |delta| AttributedDelta {
        author: Author::user(),
        delta,
    };
    barrier("attached");
    if owner {
        let line = SessionId::new();
        let mint = replica
            .author(GraphRecord {
                line,
                bases: vec![],
                event: GraphLineEvent::Mint,
            })
            .await
            .unwrap();
        let reference = replica.media_from_cache(&cache).stage(&take).await.unwrap();
        replica
            .author(GraphRecord {
                line,
                bases: vec![mint],
                event: GraphLineEvent::Edit {
                    entries: vec![
                        attributed(CapturedDelta::ReplayAddNodeWithIdIfMissing {
                            id: node.to_string(),
                            url: "mere:take".into(),
                            position: [0.0, 0.0],
                        }),
                        attributed(CapturedDelta::ReplaySetNodeFacetById {
                            node_id: node.to_string(),
                            facet: "music.take/v1".into(),
                            value_json: serde_json::to_string(&reference).unwrap(),
                        }),
                    ],
                },
            })
            .await
            .unwrap();
    }
    let view = tokio::time::timeout(Duration::from_secs(90), async {
        loop {
            let view = replica.view().await.unwrap();
            if view.revisions.len() == 2 {
                break view;
            }
            tokio::time::sleep(pause).await;
        }
    })
    .await
    .expect("two signed operations cross the network");
    let (&line, heads) = view.heads.first_key_value().unwrap();
    let head = *heads.first().unwrap();
    let graph = &view.revisions[&head].state.graph;
    let value = graph
        .facets()
        .get(&node, &pandect::facet_store::FacetId::new("music.take/v1"))
        .unwrap();
    let reference: MereBlobRef = serde_json::from_value(value.clone()).unwrap();
    if !owner {
        let hash = transport::BlobHash::from_bytes(reference.transport);
        assert!(!host.blobs().has(hash).await.unwrap());
        assert_eq!(
            replica
                .media_from_cache(&cache)
                .read(&reference)
                .await
                .unwrap(),
            take
        );
        assert!(cache.contains_for_test(&reference).await);
        cache.evict(&reference).await.unwrap();
        tokio::time::timeout(Duration::from_secs(45), async {
            while host.blobs().has(hash).await.unwrap() {
                tokio::time::sleep(pause).await;
            }
        })
        .await
        .expect("unleased transfer collected");
        assert_eq!(
            replica
                .media_from_cache(&cache)
                .read(&reference)
                .await
                .unwrap(),
            take
        );
    }
    // Each author queues an edit against the common base before accepting
    // the other's new operation, just like the in-process regression.
    let gate = replica.authoring.lock().await;
    barrier("edit");
    let edit = GraphRecord {
        line,
        bases: vec![head],
        event: GraphLineEvent::Edit {
            entries: vec![attributed(CapturedDelta::ReplaySetNodeTitleById {
                node_id: node.to_string(),
                title: if owner { "owner" } else { "reader" }.into(),
            })],
        },
    };
    let (change, ()) = tokio::join!(biased; replica.author(edit), async {drop(gate);});
    let local = change.unwrap();
    let heads = tokio::time::timeout(Duration::from_secs(90), async {
        loop {
            let view = replica.view().await.unwrap();
            if view.heads[&line].len() == 2 {
                break view.heads[&line].clone();
            }
            tokio::time::sleep(pause).await;
        }
    })
    .await
    .expect("both writers see both heads");
    assert!(heads.contains(&local));
    barrier("branched");
    if owner {
        let starting = *heads.first().unwrap();
        replica
            .author(GraphRecord {
                line,
                bases: heads.into_iter().collect(),
                event: GraphLineEvent::Resolve {
                    starting,
                    entries: Vec::new(),
                },
            })
            .await
            .unwrap();
    }
    let resolved = tokio::time::timeout(Duration::from_secs(90), async {
        loop {
            let view = replica.view().await.unwrap();
            if view.heads[&line].len() == 1 && view.revisions.len() == 5 {
                break *view.heads[&line].first().unwrap();
            }
            tokio::time::sleep(pause).await;
        }
    })
    .await
    .expect("the resolution crossed the paired lane");
    send("resolved", resolved);
    assert_eq!(receive::<RevisionId>(), resolved);
    replica.close().await.unwrap();
}
