// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Statement-aware relation writes: handles, dedup, and the two strata.

use super::*;

/// The statement-aware write API (petgraph-RDF Phase 1): assert returns a
/// device-safe fact handle; content-dedup returns the SAME handle (updating
/// metadata in place); retract-by-id removes exactly that fact, clears the
/// bucket, and removes the petgraph edge when the payload empties.
#[test]
fn statement_assert_dedups_by_content_and_retracts_by_id() {
    use crate::graph::SemanticStatementSpec;
    use crate::types::GraphScope;

    let mut graph = Graph::new();
    let a = graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));
    let b = graph.add_node("https://b.com".to_string(), Point2D::new(1.0, 1.0));

    let cites = SemanticStatementSpec {
        predicate: "http://purl.org/spar/cito/cites".to_string(),
        graph_scope: GraphScope::User,
        provenance_iri: Some("mere://persona/mark".to_string()),
        asserted_at_ms: Some(1_000),
        ..Default::default()
    };
    let (edge, first) = graph
        .assert_semantic_statement(a, b, cites.clone())
        .unwrap();
    assert!(first.changed, "fresh statement asserts");

    // Same content on a different scope = a SECOND fact on the same pair.
    let source_scope = SemanticStatementSpec {
        graph_scope: GraphScope::Source,
        ..cites.clone()
    };
    let (edge2, second) = graph.assert_semantic_statement(a, b, source_scope).unwrap();
    assert_eq!(edge, edge2, "one pair bucket");
    assert!(second.changed);
    assert_ne!(first.statement_id, second.statement_id);
    assert_eq!(
        graph
            .get_relation(edge)
            .unwrap()
            .semantic_statements()
            .len(),
        2
    );

    // Exact re-assert dedups to the same handle, no change.
    let (_, again) = graph
        .assert_semantic_statement(a, b, cites.clone())
        .unwrap();
    assert_eq!(again.statement_id, first.statement_id);
    assert!(!again.changed, "identical statement is a no-op");

    // Metadata update on the deduped statement keeps the handle, reports change.
    let relabeled = SemanticStatementSpec {
        label: Some("cited in the intro".to_string()),
        ..cites
    };
    let (_, updated) = graph.assert_semantic_statement(a, b, relabeled).unwrap();
    assert_eq!(updated.statement_id, first.statement_id);
    assert!(updated.changed);

    // Precise withdrawal: the other held statement survives; the first stays
    // available as history after its tombstone is recorded.
    assert!(graph.retract_semantic_statement(a, b, &first.statement_id));
    assert_eq!(
        graph
            .get_relation(edge)
            .unwrap()
            .held_semantic_statements()
            .count(),
        1
    );
    assert!(
        !graph.retract_semantic_statement(a, b, &first.statement_id),
        "retract is idempotent per id"
    );
    assert!(graph.retract_semantic_statement(a, b, &second.statement_id));
    assert!(
        graph.get_relation(edge).is_some() && graph.resource_relations().count() == 1,
        "withdrawal keeps its exact Resource bucket until compaction"
    );
}

#[test]
fn test_assert_relation_keeps_surface_and_resource_semantics_separate() {
    let mut graph = Graph::new();
    let a = graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));
    let b = graph.add_node("https://b.com".to_string(), Point2D::new(1.0, 1.0));

    let resource = graph.assert_relation(a, b, hyperlink()).unwrap();
    graph
        .assert_relation(a, b, user_grouped(Some("tab-group")))
        .unwrap();

    assert_eq!(graph.edge_count(), 1);
    let edge_key = graph.find_edge_key(a, b).unwrap();
    let payload = graph.get_edge(edge_key).unwrap();
    assert!(
        !payload.has_relation(&mere::model::RelationSelector::predicate(
            mere::profile::core::iri(mere::profile::core::ids::REL_HYPERLINK)
        ))
    );
    let content = graph.get_relation(resource).unwrap();
    assert!(
        content.has_relation(&mere::model::RelationSelector::predicate(
            mere::profile::core::iri(mere::profile::core::ids::REL_HYPERLINK)
        ))
    );
    assert!(
        !content.has_relation(&mere::model::RelationSelector::predicate(
            mere::profile::core::iri(mere::profile::core::ids::REL_USER_GROUPED)
        ))
    );
    assert!(
        payload.has_relation(&mere::model::RelationSelector::predicate(
            mere::profile::core::iri(mere::profile::core::ids::REL_USER_GROUPED)
        ))
    );
    assert_eq!(payload.label(), Some("tab-group"));
    assert_eq!(graph.relations().count(), 1);
    assert_eq!(graph.resource_relations().count(), 1);
    assert_eq!(graph.projected_relations().count(), 2);
}

#[test]
fn test_statement_bucket_keeps_multiple_predicates_on_one_stored_edge() {
    let mut graph = Graph::new();
    let a = graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));
    let b = graph.add_node("https://b.com".to_string(), Point2D::new(1.0, 1.0));

    let key = graph.assert_relation(a, b, cites()).unwrap();
    graph
        .assert_semantic_predicate(a, b, "https://schema.org/citation".to_string())
        .unwrap();

    assert_eq!(graph.edge_count(), 0);
    assert_eq!(graph.resource_relations().count(), 1);
    let payload = graph.get_relation(key).unwrap();
    assert_eq!(payload.semantic_statements().len(), 2);
    assert!(payload.semantic_statements().iter().any(|statement| {
        statement.predicate == mere::profile::core::iri(mere::profile::core::ids::REL_CITES)
            && statement.predicate == "https://mere.computer/ns/rel#cites"
    }));
    assert!(payload.semantic_statements().iter().any(|statement| {
        crate::workspace::id(&statement.predicate).is_none()
            && statement.predicate == "https://schema.org/citation"
    }));
}

#[test]
fn test_assert_relation_preserves_generic_semantic_subkind() {
    let mut graph = Graph::new();
    let a = graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));
    let b = graph.add_node("https://b.com".to_string(), Point2D::new(1.0, 1.0));

    let edge_key = graph
        .assert_relation(
            a,
            b,
            crate::graph::RelationClaim::with_label(
                mere::profile::core::ids::REL_SAME_ENTITY_AS,
                Some("identity".to_string()),
            ),
        )
        .expect("semantic relation should be asserted");

    assert!(matches!(edge_key, RelationKey::Resource(_)));
    assert!(graph.find_edge_key(a, b).is_none());
    let payload = graph
        .get_relation(edge_key)
        .expect("semantic payload should exist");
    assert!(
        payload.has_relation(&mere::model::RelationSelector::predicate(
            mere::profile::core::iri(mere::profile::core::ids::REL_SAME_ENTITY_AS)
        ))
    );
    assert_eq!(payload.label(), Some("identity"));

    let semantic_edges = graph
        .projected_relations()
        .map(|(_, row)| row)
        .collect::<Vec<_>>();
    assert!(semantic_edges.iter().any(|edge| {
        edge.from == a
            && edge.to == b
            && edge.kind
                == crate::graph::RelationTerm::of(mere::profile::core::ids::REL_SAME_ENTITY_AS)
    }));
}
