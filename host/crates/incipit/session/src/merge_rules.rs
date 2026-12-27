use std::collections::{HashMap, HashSet};

use kernel::persistence::EdgeRecord;
use kernel::persistence::{GraphSnapshot, PersistedNode};
pub use pandect::merge_rules::{
    FacetMerge, RuleError, layer_resource_record, merge_resource_facet, resource_facet_has_rule,
};

pub fn layer_surface(target: &mut PersistedNode, incoming: &PersistedNode) {
    for tag in &incoming.tags {
        if !target.tags.contains(tag) {
            target.tags.push(tag.clone());
        }
    }
    for property in &incoming.properties {
        if !target
            .properties
            .iter()
            .any(|held| held.predicate == property.predicate)
        {
            target.properties.push(property.clone());
        }
    }
}

pub fn edge_signature<E: EdgeRecord + std::fmt::Debug>(edge: &E) -> (String, String, String) {
    (
        edge.edge().from_node_id.clone(),
        edge.edge().to_node_id.clone(),
        format!("{edge:?}"),
    )
}

pub fn check_assertion_handles(snapshot: &GraphSnapshot) -> Result<(), RuleError> {
    let surfaces: HashSet<_> = snapshot
        .nodes
        .iter()
        .filter_map(|node| uuid::Uuid::parse_str(&node.node_id).ok())
        .collect();
    let mut handles = HashMap::new();
    for (resource, edge) in snapshot
        .edges
        .iter()
        .filter(|edge| {
            [&edge.from_node_id, &edge.to_node_id]
                .into_iter()
                .all(|id| {
                    uuid::Uuid::parse_str(id)
                        .ok()
                        .is_some_and(|id| surfaces.contains(&id))
                })
        })
        .map(|edge| (false, &edge.edge))
        .chain(snapshot.resource_edges.iter().map(|edge| (true, edge)))
    {
        for statement in edge.retained_assertions() {
            let identity = (
                resource,
                uuid::Uuid::parse_str(&edge.from_node_id).map_err(|_| edge.from_node_id.as_str()),
                uuid::Uuid::parse_str(&edge.to_node_id).map_err(|_| edge.to_node_id.as_str()),
                statement,
            );
            if let Some(previous) = handles.insert(statement.statement_id.as_str(), identity)
                && previous != identity
            {
                return Err(RuleError(format!(
                    "assertion {:?} has conflicting domain, endpoints or payload during composition",
                    statement.statement_id
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use euclid::default::Point2D;
    use kernel::graph::Graph;
    use kernel::graph::fixtures::GraphFixtures;
    use mere::model::{AssertionBasis, GraphScope};
    use mere::model::{PersistedEdge, PersistedSemanticStatement};

    #[test]
    fn canonical_assertion_handle_collisions_are_checked_across_pairs() {
        let mut graph = Graph::new();
        graph.add_node("https://one.test/".into(), Point2D::new(0.0, 0.0));
        graph.add_node("https://two.test/".into(), Point2D::new(1.0, 0.0));
        graph.add_node("https://three.test/".into(), Point2D::new(2.0, 0.0));
        let mut snapshot = graph.to_snapshot();
        let statement = PersistedSemanticStatement {
            statement_id: "canonical-collision".into(),
            predicate: "urn:test:claim".into(),
            label: Some("same reason".into()),
            graph_scope: GraphScope::User,
            provenance_iri: Some("urn:test:author".into()),
            asserted_at_ms: Some(10),
            first_asserted_ms: Some(10),
            withdrawn: None,
            basis: AssertionBasis {
                note: Some("same reason".into()),
                ..Default::default()
            },
        };
        let edge = |from: &str, to: &str| PersistedEdge {
            from_node_id: from.into(),
            to_node_id: to.into(),
            semantic: None,
            containment: None,
            imported: None,
            provenance: None,
            assertions: Some(vec![statement.clone()]),
        };
        let from = snapshot.nodes[0].node_id.clone();
        let to = snapshot.nodes[1].node_id.clone();
        let other_to = snapshot.nodes[2].node_id.clone();
        let first = edge(&from, &to);
        let identical_copy = first.clone();
        snapshot.edges = vec![first.into(), identical_copy.into()];
        assert!(check_assertion_handles(&snapshot).is_ok());

        snapshot.edges.push(edge(&from, &other_to).into());
        assert!(check_assertion_handles(&snapshot).is_err());
    }
}
