// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Shared, read-only relationship navigation over the kernel's canonical projection.
//! Hosts retain navigation admission, actions, graph ownership and persistence.
//! Direction and kind are retained even when several relations share a member.
pub mod browser;

use kernel::graph::{Graph, RelationTerm};
use kernel::workspace::ids as ws;
use mere::profile::core::ids;

/// A bounded, live one-hop neighborhood over canonical projected relations.
/// A missing root is refused; an isolated root remains a one-member scope.
pub fn neighborhood_members(graph: &Graph, root: uuid::Uuid) -> Option<Vec<uuid::Uuid>> {
    let (key, _) = graph.get_node_by_id(root)?;
    let mut members = std::collections::BTreeSet::from([root]);
    for (_, relation) in graph.projected_relations() {
        let other = if relation.from == key {
            relation.to
        } else if relation.to == key {
            relation.from
        } else {
            continue;
        };
        if let Some(node) = graph.get_node(other) {
            members.insert(node.id);
        }
    }
    Some(members.into_iter().collect())
}

/// Live membership for a graph-bearing destination. Presentation remains with
/// the host; an empty graph is a valid, empty preview.
pub fn scope_members<G: Clone + PartialEq>(
    graph: &Graph,
    place: &browser::ScopePlace<G, uuid::Uuid>,
) -> Option<Vec<uuid::Uuid>> {
    use browser::ScopeLevel;
    match place.level {
        ScopeLevel::Graph => Some(graph.nodes().map(|(_, n)| n.id).collect()),
        ScopeLevel::Neighborhood => neighborhood_members(graph, place.root.or(place.focus)?),
        ScopeLevel::Document => place
            .focus
            .filter(|id| graph.get_node_by_id(*id).is_some())
            .map(|id| vec![id]),
        ScopeLevel::Overmap | ScopeLevel::Forme(_) => None,
    }
}

/// How hosts list relationship rows: one page size and one wording, so the
/// same document reads the same in every Related list.
pub const RELATIONSHIPS_PAGE_SIZE: usize = 6;
pub const RELATIONSHIPS_NOUN: &str = "relationships";
pub const NO_RELATIONSHIPS: &str = "No relationships recorded for this document";

/// A relationship row's second line: how the other document relates, and where it is.
pub fn relationship_detail<G>(row: &RelationshipRow<G>) -> String {
    format!("{} · {}", row.relationship, row.address)
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RelationshipTarget<G = uuid::Uuid> {
    pub graph: G,
    pub source: uuid::Uuid,
    pub member: uuid::Uuid,
    pub kind: RelationTerm,
    pub incoming: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelationshipRow<G = uuid::Uuid> {
    pub target: RelationshipTarget<G>,
    pub title: String,
    pub relationship: String,
    pub address: String,
}

pub fn relationships<G: Copy + Eq + std::hash::Hash>(
    graph_id: G,
    graph: &Graph,
    source: uuid::Uuid,
) -> Vec<RelationshipRow<G>> {
    let Some((key, _)) = graph.get_node_by_id(source) else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    let mut rows = Vec::new();
    for (_, relation) in graph.projected_relations() {
        let incoming = relation.to == key;
        let other = if relation.from == key {
            relation.to
        } else if incoming {
            relation.from
        } else {
            continue;
        };
        let Some(node) = graph.get_node(other) else {
            continue;
        };
        if node.id == source {
            continue;
        }
        let target = RelationshipTarget {
            graph: graph_id,
            source,
            member: node.id,
            kind: relation.kind.clone(),
            incoming: relation.from != key,
        };
        // Open predicates share one row per member and direction, as before.
        if seen.insert((node.id, target.incoming, relation.kind.selector())) {
            rows.push(RelationshipRow {
                relationship: relationship_label(&relation.kind, target.incoming),
                target,
                title: graph.node_display_label(other),
                address: node.url().to_string(),
            });
        }
    }
    rows.sort_by(|a, b| {
        a.relationship
            .cmp(&b.relationship)
            .then(a.title.cmp(&b.title))
            .then(a.target.member.cmp(&b.target.member))
    });
    rows
}

/// A relationship's phrase, out of and into the document, by its predicate's
/// generated id or family; a non-semantic one also names its predicate.
fn relationship_label(kind: &RelationTerm, incoming: bool) -> String {
    let (out, into) = match (kind.id(), kind.family()) {
        _ if kind.is_traversal() => ("Went to", "Reached from"),
        (Some(ids::REL_HYPERLINK), _) => ("Links to", "Linked from"),
        (Some(ids::REL_CITES), _) => ("Cites", "Cited by"),
        (Some(ids::REL_QUOTES), _) => ("Quotes", "Quoted by"),
        (Some(ids::REL_SUMMARIZES), _) => ("Summarizes", "Summarized by"),
        (Some(ids::REL_ELABORATES), _) => ("Elaborates on", "Elaborated by"),
        (Some(ids::REL_EXAMPLE_OF), _) => ("Example of", "Has example"),
        (Some(ids::REL_SUPPORTS), _) => ("Supports", "Supported by"),
        (Some(ids::REL_CONTRADICTS), _) => ("Contradicts", "Contradicted by"),
        (Some(ids::REL_QUESTIONS), _) => ("Questions", "Questioned by"),
        (Some(ids::REL_SAME_ENTITY_AS), _) => ("Same entity as", "Same entity as"),
        (Some(ids::REL_DUPLICATE_OF), _) => ("Duplicate of", "Has duplicate"),
        (Some(ids::REL_CANONICAL_MIRROR_OF), _) => ("Canonical mirror of", "Has canonical mirror"),
        (Some(ids::REL_DEPENDS_ON), _) => ("Depends on", "Required by"),
        (Some(ids::REL_BLOCKS), _) => ("Blocks", "Blocked by"),
        (Some(ids::REL_NEXT_STEP), _) => ("Next step", "Previous step"),
        (Some(ids::REL_USER_GROUPED), _) => ("Grouped with", "Grouped with"),
        (Some(ids::REL_AGENT_DERIVED), _) => ("Derived relation to", "Derived relation from"),
        (_, ids::FAMILY_CONTAINMENT) => ("Contains", "Contained by"),
        (_, ws::FAMILY_ARRANGEMENT) => ("Arranged with", "Arranged with"),
        (_, ids::FAMILY_IMPORTED) => ("Import relation to", "Import relation from"),
        (_, ids::FAMILY_PROVENANCE) => ("Derived from", "Source for"),
        _ => ("Relation to", "Relation from"),
    };
    let label = if incoming { into } else { out };
    if kind.family() == ids::FAMILY_SEMANTIC || kind.is_traversal() {
        return label.into();
    }
    // The predicate's English label, the family prefix dropped.
    let name = kind
        .id()
        .and_then(|id| kernel::workspace::terms().get(id))
        .map(|entry| entry.display_label("en"))
        .unwrap_or_default();
    format!("{label} · {}", name.replace('-', " "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernel::graph::apply::{add_node, assert_relation};
    use kernel::graph::fixtures::GraphFixtures;
    #[test]
    fn shared_rows_keep_predicate_direction_graph_and_access_identity() {
        let mut graph = Graph::new();
        let a = add_node(
            &mut graph,
            Some(uuid::Uuid::from_u128(1)),
            "https://same.test/a".into(),
            Default::default(),
        );
        let b = add_node(
            &mut graph,
            Some(uuid::Uuid::from_u128(2)),
            "https://same.test/b".into(),
            Default::default(),
        );
        for (from, to, kind) in [
            (a, b, mere::profile::core::ids::REL_HYPERLINK),
            (a, b, mere::profile::core::ids::REL_CITES),
            (b, a, mere::profile::core::ids::REL_QUOTES),
        ] {
            assert_relation(&mut graph, from, to, kernel::graph::RelationClaim::of(kind)).unwrap();
        }
        let before = graph.projected_relations().count();
        let rows = relationships(42u64, &graph, uuid::Uuid::from_u128(1));
        assert_eq!(rows.len(), 3);
        assert!(
            rows.iter()
                .all(|r| r.target.graph == 42 && r.target.member == uuid::Uuid::from_u128(2))
        );
        for label in ["Links to", "Cites", "Quoted by"] {
            assert!(rows.iter().any(|r| r.relationship == label));
        }
        let rows = relationships(42u64, &graph, uuid::Uuid::from_u128(2));
        for label in ["Linked from", "Cited by", "Quotes"] {
            assert!(rows.iter().any(|r| r.relationship == label));
        }
        assert!(relationships(42u64, &graph, uuid::Uuid::nil()).is_empty());
        assert_eq!(graph.node_count(), 2);
        assert_eq!(graph.projected_relations().count(), before);
    }

    #[test]
    fn a_document_has_one_name_in_every_row() {
        let mut graph = Graph::new();
        let a = add_node(
            &mut graph,
            Some(uuid::Uuid::from_u128(1)),
            "https://same.test/a".into(),
            Default::default(),
        );
        let b = add_node(
            &mut graph,
            Some(uuid::Uuid::from_u128(2)),
            "https://same.test/b".into(),
            Default::default(),
        );
        let c = add_node(
            &mut graph,
            Some(uuid::Uuid::from_u128(3)),
            "https://same.test/c".into(),
            Default::default(),
        );
        graph.get_node_mut(c).unwrap().title = "Third".into();
        for to in [b, c] {
            assert_relation(
                &mut graph,
                a,
                to,
                kernel::graph::RelationClaim::of(mere::profile::core::ids::REL_CITES),
            )
            .unwrap();
        }
        let rows = relationships(0u8, &graph, uuid::Uuid::from_u128(1));
        for (key, title) in [(b, "same.test/b"), (c, "Third")] {
            let row = rows
                .iter()
                .find(|r| Some(r.target.member) == graph.get_node(key).map(|n| n.id))
                .unwrap();
            assert_eq!(row.title, title);
            assert_eq!(row.title, graph.node_display_label(key));
        }
        assert_eq!(
            relationship_detail(rows.iter().find(|r| r.title == "Third").unwrap()),
            "Cites · https://same.test/c"
        );
    }
}
