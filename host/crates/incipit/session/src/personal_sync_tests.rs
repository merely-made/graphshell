// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! pandect's retraction-by-selector test (Mere 675fd8111, `personal_sync.rs`)
//! over incipit-graph, through the fold (engine split D272): a semantic one is
//! refused by name (long-runs D88, C-G3), a non-semantic one withdraws only
//! the asserter's claims. Its fixture is `tests/personal_sync.rs`'s.

use super::*;
use identity::{IdentityProvider, InMemoryProvider};
use mere::model::author::Author;
use muniment::MemoryBackend;
use uuid::Uuid;

fn hex32(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

const GRAPH: [u8; 32] = [0x77; 32];
const A: Uuid = Uuid::from_u128(0xa1);
const B: Uuid = Uuid::from_u128(0xb2);

fn relation() -> pandect::personal_sync::RelationClaim {
    pandect::personal_sync::RelationClaim::new(
        mere::profile::core::iri(mere::profile::core::ids::REL_CITES),
        None,
    )
}

async fn assertion_fixture() -> (PersonalGraphReplica<MemoryBackend>, String, String) {
    let alice = InMemoryProvider::from_seed([0xa1; 32]);
    let bob = InMemoryProvider::from_seed([0xb2; 32]);
    let roots = [
        alice.master_public_key().to_bytes(),
        bob.master_public_key().to_bytes(),
    ];
    let roster = SyncRoster::new(roots);
    let mut replica = PersonalGraphReplica::for_identity(
        MemoryBackend::new(),
        GRAPH,
        &alice,
        roster.clone(),
        selection(),
    )
    .unwrap();
    let mut peer =
        PersonalGraphReplica::for_identity(MemoryBackend::new(), GRAPH, &bob, roster, selection())
            .unwrap();
    let seed = replica
        .author(vec![
            PersonalGraphEvent::AddNode {
                id: A,
                address: "https://a.test/".into(),
                title: "A".into(),
            },
            PersonalGraphEvent::AddNode {
                id: B,
                address: "https://b.test/".into(),
                title: "B".into(),
            },
        ])
        .await
        .unwrap();
    peer.accept(&seed).await.unwrap();
    replica
        .author(vec![PersonalGraphEvent::AssertRelation {
            from: A,
            to: B,
            relation: relation(),
            assertion_version: None,
            statement_id: None,
            asserted_at_ms: None,
            basis: None,
        }])
        .await
        .unwrap();
    let assertion = peer
        .author(vec![PersonalGraphEvent::AssertRelation {
            from: A,
            to: B,
            relation: relation(),
            assertion_version: None,
            statement_id: None,
            asserted_at_ms: None,
            basis: None,
        }])
        .await
        .unwrap();
    replica.accept(&assertion).await.unwrap();
    (
        replica,
        Author::person(hex32(&roots[0])).asserter_iri(),
        Author::person(hex32(&roots[1])).asserter_iri(),
    )
}

fn assertion_statements(projection: &SyncProjection<Graph>) -> Vec<mere::model::SemanticStatement> {
    let from = projection.graph.get_node_key_by_id(A).unwrap();
    let to = projection.graph.get_node_key_by_id(B).unwrap();
    projection
        .graph
        .projected_relations_between(from, to)
        .flat_map(|(_, edge)| edge.payload().held_assertions().cloned())
        .collect()
}

fn selection() -> SyncSelection {
    SyncSelection::default()
        .with_facets(["graphshell.test/v1"])
        .with_access_records(true)
        .with_saved_scenes(true)
        .with_handler_preferences(true)
        .with_blob_availability(true)
}

fn retract(selector: mere::model::RelationSelector) -> PersonalGraphEvent {
    PersonalGraphEvent::RetractRelation {
        from: A,
        to: B,
        selector,
    }
}

/// Long-runs D88 (C-G3): a semantic retraction by selector, once withdrawn
/// by the fold, is refused by name and withdraws nothing.
#[tokio::test]
async fn p1_sync_a_semantic_retraction_by_selector_is_refused_by_name() {
    use mere::model::RelationSelector;
    use mere::profile::core::{self as core_pack, ids};

    let (replica, alice, _) = assertion_fixture().await;
    let mut projection = replica.projection_with(&IncipitFold).await.unwrap();
    let before = assertion_statements(&projection);
    assert!(!before.is_empty());
    for selector in [
        RelationSelector::predicate(core_pack::iri(ids::REL_CITES)),
        RelationSelector::family(ids::FAMILY_SEMANTIC),
    ] {
        let error = IncipitFold
            .apply(&mut projection.graph, &alice, "fallback", &retract(selector))
            .unwrap_err()
            .to_string();
        assert!(
            error.contains(&format!(
                "in an old form this build does not read ({SEMANTIC_RETRACTION_BY_SELECTOR})"
            )),
            "{error}"
        );
    }
    assert_eq!(assertion_statements(&projection), before, "nothing withdrawn");
}

/// A non-semantic retraction by selector withdraws only the asserter's own
/// held claims, keeping every peer's with its full metadata.
#[tokio::test]
async fn p1_sync_a_selector_retraction_keeps_exact_claims_in_both_stores() {
    use kernel::workspace::{self, ids as ws};
    use mere::model::{PersistedEdge, PersistedSemanticStatement};

    let frame_member = workspace::iri(ws::REL_ARRANGEMENT_FRAME_MEMBER);
    let (replica, alice, bob) = assertion_fixture().await;
    let mut projection = replica.projection_with(&IncipitFold).await.unwrap();
    let statements = [
        (&alice, "urn:sync:surface:alice", 100),
        (&bob, "urn:sync:surface:bob", 200),
    ]
    .into_iter()
    .map(|(asserter, id, at)| PersistedSemanticStatement {
        statement_id: id.into(),
        predicate: frame_member.into(),
        label: Some("held Surface claim".into()),
        basis: AssertionBasis {
            note: Some("held Surface claim".into()),
            ..Default::default()
        },
        graph_scope: GraphScope::Default,
        provenance_iri: Some(asserter.clone()),
        asserted_at_ms: Some(at),
        first_asserted_ms: Some(at),
        withdrawn: None,
    })
    .collect();
    apply_graph_delta(
        &mut projection.graph,
        GraphDelta::ReplaySetEdgesByIds {
            from_id: A,
            to_id: B,
            edges: vec![
                PersistedEdge {
                    from_node_id: A.to_string(),
                    to_node_id: B.to_string(),
                    semantic: None,
                    containment: None,
                    imported: None,
                    provenance: None,
                    assertions: Some(statements),
                }
                .into(),
            ],
        },
    );
    assert_eq!(
        projection.graph.edge_count(),
        1,
        "raw Surface positive control"
    );
    assert_eq!(projection.graph.resource_relations().count(), 1);
    let before = assertion_statements(&projection);
    assert_eq!(before.len(), 4);
    assert!(before.iter().all(|s| s.asserted_at_ms.is_some()));
    for (id, at) in [
        ("urn:sync:surface:alice", 100),
        ("urn:sync:surface:bob", 200),
    ] {
        assert_eq!(
            before
                .iter()
                .find(|s| s.statement_id == id)
                .unwrap()
                .asserted_at_ms,
            Some(at),
            "raw exact capture retains its recorded time",
        );
    }
    IncipitFold
        .apply(
            &mut projection.graph,
            &alice,
            "fallback",
            &retract(mere::model::RelationSelector::predicate(frame_member)),
        )
        .unwrap();
    assert_eq!(
        assertion_statements(&projection),
        before
            .iter()
            .filter(|s| !(s.provenance_iri.as_deref() == Some(alice.as_str())
                && s.predicate == frame_member))
            .cloned()
            .collect::<Vec<_>>(),
        "the asserter's claim is withdrawn; the peer's and the semantic ones stay",
    );
    assert!(
        assertion_statements(&projection)
            .iter()
            .any(|s| s.provenance_iri.as_deref() == Some(bob.as_str()) && s.predicate == frame_member)
    );
    assert_eq!(projection.graph.edge_count(), 1);
    assert_eq!(projection.graph.resource_relations().count(), 1);
}
