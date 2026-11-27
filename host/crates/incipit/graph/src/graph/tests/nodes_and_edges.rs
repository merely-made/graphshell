// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Node + edge CRUD, lifecycle, and iterator tests.

use super::super::*;

fn hyperlink() -> crate::graph::RelationClaim {
    crate::graph::RelationClaim::of(mere::profile::core::ids::REL_HYPERLINK)
}

fn user_grouped(label: Option<&str>) -> crate::graph::RelationClaim {
    crate::graph::RelationClaim::with_label(
        mere::profile::core::ids::REL_USER_GROUPED,
        label.map(str::to_string),
    )
}

fn cites() -> crate::graph::RelationClaim {
    crate::graph::RelationClaim::of(mere::profile::core::ids::REL_CITES)
}

#[test]
fn test_graph_new() {
    let graph = Graph::new();
    assert_eq!(graph.node_count(), 0);
    assert_eq!(graph.edge_count(), 0);
}

#[test]
fn url_grouping_key_matches_site_kanban_authority() {
    assert_eq!(
        Graph::url_grouping_key("https://example.test:8443/a?b#c"),
        "example.test:8443"
    );
    assert_eq!(Graph::url_grouping_key("mere:opaque"), "mere:opaque");
}

#[test]
fn test_add_node() {
    let mut graph = Graph::new();
    let pos = Point2D::new(100.0, 200.0);
    let key = graph.add_node("https://example.com".to_string(), pos);

    let node = graph.get_node(key).unwrap();
    assert_eq!(node.url(), "https://example.com");
    assert_eq!(node.title, "https://example.com");
    assert_eq!(graph.node_is_pinned(key), Some(false));
}

#[test]
fn node_namespace_id_is_deterministic_v5() {
    // The deriver the ingest layer uses for cross-host identity: a URL maps to a
    // stable name-based UUIDv5, and distinct URLs map to distinct ids. (Raw
    // add_node keeps random ids; see test_duplicate_url_nodes_have_distinct_ids.)
    let a = Graph::node_namespace_id("https://example.com/x");
    let b = Graph::node_namespace_id("https://example.com/x");
    assert_eq!(a, b, "same URL yields the same id on any host");
    assert_eq!(a.get_version_num(), 5, "a name-based UUIDv5, not random");
    assert_ne!(
        a,
        Graph::node_namespace_id("https://example.com/y"),
        "a different URL gets a different id",
    );
}

#[test]
fn test_add_multiple_nodes() {
    let mut graph = Graph::new();
    let key1 = graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));
    let key2 = graph.add_node("https://b.com".to_string(), Point2D::new(1.0, 1.0));
    let key3 = graph.add_node("https://c.com".to_string(), Point2D::new(2.0, 2.0));

    assert_eq!(graph.node_count(), 3);
    assert!(graph.get_node(key1).is_some());
    assert!(graph.get_node(key2).is_some());
    assert!(graph.get_node(key3).is_some());
}

#[test]
fn test_duplicate_url_nodes_have_distinct_ids() {
    let mut graph = Graph::new();
    let key1 = graph.add_node("https://same.com".to_string(), Point2D::new(0.0, 0.0));
    let key2 = graph.add_node("https://same.com".to_string(), Point2D::new(10.0, 10.0));

    assert_ne!(key1, key2);
    let node1 = graph.get_node(key1).unwrap();
    let node2 = graph.get_node(key2).unwrap();
    assert_ne!(node1.id, node2.id);
    assert_eq!(graph.get_nodes_by_url("https://same.com").len(), 2);
}

#[test]
fn test_get_node_by_url() {
    let mut graph = Graph::new();
    graph.add_node("https://example.com".to_string(), Point2D::new(0.0, 0.0));

    let (_, node) = graph.get_node_by_url("https://example.com").unwrap();
    assert_eq!(node.url(), "https://example.com");

    assert!(graph.get_node_by_url("https://notfound.com").is_none());
}

#[test]
fn test_get_node_mut() {
    let mut graph = Graph::new();
    let key = graph.add_node("https://example.com".to_string(), Point2D::new(0.0, 0.0));

    assert!(graph.set_node_pinned(key, true));
    assert_eq!(graph.node_is_pinned(key), Some(true));
}

// `test_projected_position_is_the_single_node_position` left with `Node.position`
// (S2): position is no longer graph truth (not a node field, not in the
// snapshot). The live position is seiche's; the durable one the cartography
// sidecar's.

#[test]
fn test_assert_relation() {
    let mut graph = Graph::new();
    let node1 = graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));
    let node2 = graph.add_node("https://b.com".to_string(), Point2D::new(1.0, 1.0));

    graph.assert_relation(node1, node2, hyperlink()).unwrap();

    // Check adjacency via graph methods
    assert_eq!(graph.projected_relations_between(node1, node2).count(), 1);
    assert!(
        !graph.has_edge_between(node1, node2),
        "Surface adjacency remains explicit"
    );
    assert!(!graph.has_edge_between(node2, node1));
    assert_eq!(graph.projected_outgoing_relations(node1).count(), 1);
    assert_eq!(graph.projected_incoming_relations(node2).count(), 1);
}

#[test]
fn test_assert_relation_invalid_nodes() {
    let mut graph = Graph::new();
    let node1 = graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));

    let invalid_key = NodeIndex::new(999);

    assert!(
        graph
            .assert_relation(invalid_key, node1, hyperlink())
            .is_none()
    );
    assert!(
        graph
            .assert_relation(node1, invalid_key, hyperlink())
            .is_none()
    );
}

#[test]
fn test_assert_multiple_relations() {
    let mut graph = Graph::new();
    let node1 = graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));
    let node2 = graph.add_node("https://b.com".to_string(), Point2D::new(1.0, 1.0));
    let node3 = graph.add_node("https://c.com".to_string(), Point2D::new(2.0, 2.0));

    graph.assert_relation(node1, node2, hyperlink()).unwrap();
    graph.assert_relation(node1, node3, hyperlink()).unwrap();
    graph.assert_relation(node2, node3, hyperlink()).unwrap();

    assert_eq!(graph.resource_relations().count(), 3);

    // Check node1 has 2 outgoing neighbors
    assert_eq!(graph.projected_outgoing_relations(node1).count(), 2);

    // Check node3 has 2 incoming neighbors
    assert_eq!(graph.projected_incoming_relations(node3).count(), 2);
}

#[test]
fn test_retract_relation_by_sub_kind_between_nodes() {
    let mut graph = Graph::new();
    let a = graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));
    let b = graph.add_node("https://b.com".to_string(), Point2D::new(1.0, 1.0));

    graph.assert_relation(a, b, hyperlink()).unwrap();
    graph.assert_relation(a, b, user_grouped(None)).unwrap();

    let removed = graph.retract_relations(
        a,
        b,
        mere::model::RelationSelector::predicate(mere::profile::core::iri(
            mere::profile::core::ids::REL_USER_GROUPED,
        )),
    );
    assert_eq!(removed, 1);
    assert_eq!(
        graph.edge_count(),
        1,
        "withdrawn Surface assertion remains in history"
    );
    let surface = graph
        .find_edge_key(a, b)
        .expect("retained Surface tombstone");
    assert!(
        graph.get_edge(surface).unwrap().semantic_statements()[0]
            .withdrawn
            .is_some()
    );
    let (edge_key, payload) = graph
        .projected_relations_between(a, b)
        .next()
        .expect("remaining Resource hyperlink");
    assert!(matches!(edge_key, RelationKey::Resource(_)));
    assert!(
        payload.has_relation(&mere::model::RelationSelector::predicate(
            mere::profile::core::iri(mere::profile::core::ids::REL_HYPERLINK)
        ))
    );
    assert!(
        !payload.has_relation(&mere::model::RelationSelector::predicate(
            mere::profile::core::iri(mere::profile::core::ids::REL_USER_GROUPED)
        ))
    );
}

#[test]
fn projected_neighbors_reads_both_strata_and_a_self_loop_once() {
    let mut graph = Graph::new();
    let [a, b, c, d] = ["a", "b", "c", "d"]
        .map(|name| graph.add_node(format!("https://{name}.com"), Point2D::new(0.0, 0.0)));
    graph.assert_relation(a, b, user_grouped(None)).unwrap();
    graph.assert_relation(c, a, hyperlink()).unwrap();
    graph.assert_relation(a, a, user_grouped(None)).unwrap();
    graph.assert_relation(d, d, hyperlink()).unwrap();

    let neighbors = |key| {
        let mut found: Vec<_> = graph.projected_neighbors(key).collect();
        found.sort_by_key(|node| node.index());
        found
    };
    assert_eq!(
        neighbors(a),
        vec![a, b, c],
        "Surface b, Resource c, itself once"
    );
    assert_eq!(neighbors(c), vec![a]);
    assert_eq!(
        neighbors(d),
        vec![d],
        "a Resource self-loop is read once too"
    );
    assert_eq!(
        graph.neighbors_undirected(a).count(),
        2,
        "the Surface reader alone sees b and itself"
    );
}

#[test]
fn retract_relations_where_leaves_what_the_predicate_refuses() {
    use crate::graph::{Retraction, SemanticStatementSpec};
    use crate::types::GraphScope;

    let mut graph = Graph::new();
    let a = graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));
    let b = graph.add_node("https://b.com".to_string(), Point2D::new(1.0, 1.0));
    for (sub_kind, graph_scope) in [
        (mere::profile::core::ids::REL_CITES, GraphScope::User),
        (mere::profile::core::ids::REL_QUOTES, GraphScope::Source),
    ] {
        let spec = SemanticStatementSpec {
            predicate: mere::profile::core::iri(sub_kind).into(),
            graph_scope,
            ..Default::default()
        };
        graph.try_assert_semantic_statement(a, b, spec).unwrap();
    }
    assert_eq!(
        graph.resource_relations().count(),
        1,
        "both live on the Resource stratum"
    );

    let semantic = mere::model::RelationSelector::family(mere::profile::core::ids::FAMILY_SEMANTIC);
    let done = graph.retract_relations_where(a, b, semantic.clone(), |s| {
        s.graph_scope == GraphScope::User
    });
    assert_eq!(
        done,
        Retraction {
            withdrawn: 1,
            refused: 1
        }
    );
    let held: Vec<_> = graph
        .projected_assertions()
        .map(|(_, _, _, statement)| crate::workspace::id(&statement.predicate))
        .collect();
    assert_eq!(held, vec![Some(mere::profile::core::ids::REL_QUOTES)]);

    let again = graph.retract_relations_where(a, b, semantic, |_| false);
    assert_eq!(
        again,
        Retraction {
            withdrawn: 0,
            refused: 1
        }
    );
}

#[test]
fn test_remove_node() {
    let mut graph = Graph::new();
    let n1 = graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));
    let n2 = graph.add_node("https://b.com".to_string(), Point2D::new(1.0, 1.0));
    let resource = graph.assert_relation(n1, n2, hyperlink()).unwrap();
    graph.assert_relation(n1, n2, user_grouped(None)).unwrap();

    assert_eq!(graph.node_count(), 2);
    assert_eq!(graph.edge_count(), 1);

    assert!(graph.remove_node(n1));
    assert_eq!(graph.node_count(), 1);
    assert_eq!(graph.edge_count(), 0); // edge auto-removed
    assert!(graph.get_node(n1).is_none());
    assert!(graph.get_node_by_url("https://a.com").is_none());

    assert!(
        graph.get_relation(resource).unwrap().has_relation(
            &mere::model::RelationSelector::predicate(mere::profile::core::iri(
                mere::profile::core::ids::REL_HYPERLINK
            ))
        ),
        "removing a Surface leaves Resource content held"
    );
    assert_eq!(graph.resource_relations().count(), 1);
    // n2 still exists
    assert!(graph.get_node(n2).is_some());
}

#[test]
fn test_remove_nonexistent_node() {
    let mut graph = Graph::new();
    assert!(!graph.remove_node(NodeIndex::new(999)));
}

#[test]
fn test_nodes_iterator() {
    let mut graph = Graph::new();
    graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));
    graph.add_node("https://b.com".to_string(), Point2D::new(1.0, 1.0));
    graph.add_node("https://c.com".to_string(), Point2D::new(2.0, 2.0));

    let urls: Vec<String> = graph.nodes().map(|(_, n)| n.url().to_string()).collect();
    assert_eq!(urls.len(), 3);
    assert!(urls.contains(&"https://a.com".to_string()));
    assert!(urls.contains(&"https://b.com".to_string()));
    assert!(urls.contains(&"https://c.com".to_string()));
}

#[test]
fn test_relations_iterator() {
    let mut graph = Graph::new();
    let node1 = graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));
    let node2 = graph.add_node("https://b.com".to_string(), Point2D::new(1.0, 1.0));
    let node3 = graph.add_node("https://c.com".to_string(), Point2D::new(2.0, 2.0));

    let _ = graph.assert_relation(node1, node2, hyperlink());
    let _ = graph.assert_relation(node1, node3, hyperlink());

    graph
        .assert_relation(node2, node3, user_grouped(None))
        .unwrap();
    assert_eq!(graph.relations().count(), 1);
    let relation_count = graph.resource_relations().count();
    assert_eq!(relation_count, 2);

    assert!(graph.resource_relations().all(|(_, _, _, payload)| {
        payload.has_relation(&mere::model::RelationSelector::predicate(
            mere::profile::core::iri(mere::profile::core::ids::REL_HYPERLINK),
        ))
    }));
}

#[test]
fn test_empty_graph_operations() {
    let graph = Graph::new();

    assert_eq!(graph.node_count(), 0);
    assert_eq!(graph.edge_count(), 0);
    assert!(graph.get_node_by_url("https://example.com").is_none());

    let invalid_key = NodeIndex::new(999);
    assert!(graph.get_node(invalid_key).is_none());
}

#[test]
fn test_node_count() {
    let mut graph = Graph::new();
    assert_eq!(graph.node_count(), 0);

    graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));
    assert_eq!(graph.node_count(), 1);

    graph.add_node("https://b.com".to_string(), Point2D::new(1.0, 1.0));
    assert_eq!(graph.node_count(), 2);
}

#[test]
fn test_edge_count() {
    let mut graph = Graph::new();
    let node1 = graph.add_node("https://a.com".to_string(), Point2D::new(0.0, 0.0));
    let node2 = graph.add_node("https://b.com".to_string(), Point2D::new(1.0, 1.0));

    assert_eq!(graph.edge_count(), 0);

    let _ = graph.assert_relation(node1, node2, hyperlink());
    assert_eq!(graph.edge_count(), 0);
    assert_eq!(graph.resource_relations().count(), 1);

    let _ = graph.assert_relation(node2, node1, hyperlink());
    assert_eq!(graph.edge_count(), 0);
    assert_eq!(graph.resource_relations().count(), 2);
    graph
        .assert_relation(node1, node2, user_grouped(None))
        .unwrap();
    assert_eq!(graph.edge_count(), 1);
    assert_eq!(graph.resource_relations().count(), 2);
}

#[path = "nodes_and_edges/revisions.rs"]
mod revisions;
#[path = "nodes_and_edges/statements.rs"]
mod statements;
