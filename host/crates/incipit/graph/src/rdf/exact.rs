// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Exact carried assertions use record captures, not live content deduplication.

use crate::graph::GraphStratum;
use crate::graph::apply::{GraphDelta, apply_graph_delta};
use crate::graph::resource_content::RESOURCE_PROPERTIES;
use crate::graph::resource_properties::merge_resource_properties;
use crate::graph::{Graph, NodeKey};
use crate::persistence::{
    GraphSnapshot, PersistedEdge, PersistedResourceFacet, PersistedSemanticStatement,
    PersistedSurfaceEdge,
};
use crate::types::NodeProperty;
use mere::EdgeContribution;

fn preflight(snapshot: &GraphSnapshot) -> bool {
    Graph::try_from_recorded_snapshot(snapshot)
        .is_ok_and(|graph| graph.validate_active_resource_assertion_handles().is_ok())
}

pub(super) fn import_properties(
    graph: &mut Graph,
    key: NodeKey,
    incoming: &[NodeProperty],
) -> bool {
    if incoming.is_empty() {
        return true;
    }
    let Some(id) = graph.shown_resource_id(key) else {
        return false;
    };
    if incoming.iter().any(|property| {
        graph
            .find_semantic_statement(&property.statement_id)
            .is_some()
            || graph.nodes().any(|(key, _)| {
                graph
                    .legacy_node_properties(key)
                    .unwrap_or_default()
                    .iter()
                    .any(|held| held.statement_id == property.statement_id)
            })
    }) {
        return false;
    }
    let Ok(properties) = merge_resource_properties(&graph.resource_properties(id), incoming) else {
        return false;
    };
    let mut snapshot = graph.to_snapshot();
    let iri = graph.resource(id).unwrap().canonical_iri();
    let Some(record) = snapshot
        .resources
        .iter_mut()
        .find(|record| record.canonical_iri == iri)
    else {
        return false;
    };
    record
        .facets
        .retain(|facet| facet.facet != RESOURCE_PROPERTIES);
    record.facets.push(PersistedResourceFacet {
        facet: RESOURCE_PROPERTIES.into(),
        value_json: serde_json::to_string(&properties).expect("properties serialize"),
    });
    let record = record.clone();
    if !preflight(&snapshot) {
        return false;
    }
    apply_graph_delta(
        graph,
        GraphDelta::ReplaySetResourceRecordById {
            resource_id: id,
            record: Some(record),
        },
    );
    incoming
        .iter()
        .all(|property| graph.resource_properties(id).contains(property))
}

pub(super) fn import_edge(
    graph: &mut Graph,
    from: NodeKey,
    to: NodeKey,
    edge: &EdgeContribution,
) -> bool {
    let Some(id) = &edge.statement_id else {
        return false;
    };
    if graph.nodes().any(|(key, _)| {
        graph
            .legacy_node_properties(key)
            .unwrap_or_default()
            .iter()
            .any(|held| &held.statement_id == id)
    }) || graph.resource_nodes().any(|resource| {
        graph
            .resource_properties(resource.id())
            .iter()
            .any(|held| &held.statement_id == id)
    }) {
        return false;
    }
    let statement = PersistedSemanticStatement {
        statement_id: id.clone(),
        predicate: edge.predicate.clone(),
        label: edge.label.clone(),
        basis: edge.basis.clone(),
        graph_scope: edge.graph_scope.clone(),
        provenance_iri: edge.provenance_iri.clone(),
        asserted_at_ms: edge.asserted_at_ms,
        first_asserted_ms: edge.first_asserted_ms,
        withdrawn: edge.withdrawn.clone(),
    };
    if graph.find_semantic_statement(id).is_some() {
        return graph
            .try_assert_persisted_semantic_statement(
                from,
                to,
                crate::graph::SemanticStatement {
                    statement_id: id.clone(),
                    predicate: edge.predicate.clone(),
                    label: edge.label.clone(),
                    basis: edge.basis.clone(),
                    graph_scope: edge.graph_scope.clone(),
                    provenance_iri: edge.provenance_iri.clone(),
                    first_asserted_ms: edge.first_asserted_ms,
                    asserted_at_ms: edge.asserted_at_ms,
                    withdrawn: edge.withdrawn.clone(),
                },
            )
            .is_ok();
    }
    let surface_pair = (
        graph.get_node(from).unwrap().id.to_string(),
        graph.get_node(to).unwrap().id.to_string(),
    );
    let resource_pair = graph
        .shown_resource_id(from)
        .zip(graph.shown_resource_id(to))
        .map(|(from, to)| (from.to_string(), to.to_string()));
    let mut snapshot = graph.to_snapshot();
    let mut held_stratum = None;
    let surface_records = snapshot.edges.iter().map(|edge| &edge.edge);
    let resource_records = snapshot.resource_edges.iter();
    let strata = surface_records
        .map(|record| (GraphStratum::Surface, record, Some(&surface_pair)))
        .chain(
            resource_records.map(|record| (GraphStratum::Resource, record, resource_pair.as_ref())),
        );
    for (stratum, record, pair) in strata {
        for held in record.retained_assertions() {
            let pair_matches = pair
                .is_some_and(|(from, to)| record.from_node_id == *from && record.to_node_id == *to);
            if held.statement_id == *id {
                return pair_matches && *held == statement;
            }
            if pair_matches
                && held.predicate == statement.predicate
                && held.graph_scope == statement.graph_scope
                && held.provenance_iri == statement.provenance_iri
            {
                if held_stratum.is_some_and(|held| held != stratum) {
                    return false;
                }
                held_stratum = Some(stratum);
            }
        }
    }
    let stratum = match held_stratum {
        Some(stratum) => stratum,
        None => match graph.effective_predicate_stratum(&edge.predicate) {
            Ok(stratum) => stratum,
            Err(_) => return false,
        },
    };
    let pair = match stratum {
        GraphStratum::Surface => surface_pair,
        GraphStratum::Resource => match resource_pair {
            Some(pair) => pair,
            None => return false,
        },
    };
    let incoming = PersistedEdge::of(pair.0.clone(), pair.1.clone(), vec![statement.clone()]);
    let delta = match stratum {
        GraphStratum::Surface => {
            let mut pairs = graph.persisted_edges_between(from, to);
            pairs.push(PersistedSurfaceEdge::from(incoming));
            // Preflight the same complete rows that will be replayed, including
            // live arrangements absent from the durable snapshot projection.
            snapshot
                .edges
                .retain(|record| record.from_node_id != pair.0 || record.to_node_id != pair.1);
            snapshot.edges.extend(pairs.iter().cloned());
            GraphDelta::ReplaySetEdgesByIds {
                from_id: graph.get_node(from).unwrap().id,
                to_id: graph.get_node(to).unwrap().id,
                edges: pairs,
            }
        },
        GraphStratum::Resource => {
            snapshot.resource_edges.push(incoming);
            GraphDelta::ReplaySetResourceEdgesByIds {
                from_resource_id: graph.shown_resource_id(from).unwrap(),
                to_resource_id: graph.shown_resource_id(to).unwrap(),
                edges: snapshot
                    .resource_edges
                    .iter()
                    .filter(|record| record.from_node_id == pair.0 && record.to_node_id == pair.1)
                    .cloned()
                    .collect(),
            }
        },
    };
    if !preflight(&snapshot) {
        return false;
    }
    apply_graph_delta(graph, delta);
    graph.find_semantic_statement(id).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::{
        PersistedNavigationTrigger, PersistedTraversalEdgeData, PersistedTraversalMetrics,
        PersistedTraversalRecord,
    };
    use crate::types::GraphScope;

    #[test]
    fn carried_import_refuses_conflicting_and_cross_store_handles_without_writes() {
        let mut graph = Graph::new();
        let from = crate::graph::apply::add_node(
            &mut graph,
            None,
            "https://from.test/".into(),
            Default::default(),
        );
        let to = crate::graph::apply::add_node(
            &mut graph,
            None,
            "https://to.test/".into(),
            Default::default(),
        );
        let mut held = NodeProperty::new("urn:predicate:literal".into(), "held".into());
        held.statement_id = "held-handle".into();
        assert!(import_properties(&mut graph, from, &[held.clone()]));
        let truth = |graph: &Graph| {
            let mut snapshot = graph.to_snapshot();
            snapshot.timestamp_secs = 0;
            serde_json::to_value(snapshot).unwrap()
        };
        let before = truth(&graph);
        let mut conflicting = held.clone();
        conflicting.value = "conflict".into();
        assert!(!import_properties(&mut graph, from, &[conflicting]));
        assert_eq!(truth(&graph), before);
        assert!(!import_properties(&mut graph, to, &[held.clone()]));
        assert_eq!(truth(&graph), before);
        let mut edge = EdgeContribution {
            subject: "https://from.test/".into(),
            object: "https://to.test/".into(),
            predicate: "urn:predicate:edge".into(),
            graph_scope: GraphScope::Default,
            statement_id: Some(held.statement_id.clone()),
            label: None,
            provenance_iri: None,
            first_asserted_ms: None,
            asserted_at_ms: None,
            withdrawn: None,
            basis: Default::default(),
        };
        assert!(!import_edge(&mut graph, from, to, &edge));
        assert_eq!(truth(&graph), before);
        edge.statement_id = Some("edge-handle".into());
        assert!(
            import_edge(&mut graph, from, to, &edge),
            "distinct handle control"
        );
        let before = truth(&graph);
        let mut property = held.clone();
        property.statement_id = "edge-handle".into();
        assert!(!import_properties(&mut graph, from, &[property]));
        assert_eq!(truth(&graph), before);
        edge.label = Some("conflicting edge".into());
        assert!(!import_edge(&mut graph, from, to, &edge));
        assert_eq!(truth(&graph), before);
        let resource = graph.shown_resource_id(from).unwrap();
        assert_eq!(graph.resource_properties(resource), vec![held.clone()]);
        held.statement_id = "fresh-handle".into();
        assert!(
            import_properties(&mut graph, to, &[held.clone()]),
            "distinct property control"
        );
        assert_eq!(
            graph.resource_properties(graph.shown_resource_id(to).unwrap()),
            vec![held]
        );
    }

    #[test]
    fn exact_ingest_writes_canonical_records_with_family_from_predicate_iri() {
        let mut graph = Graph::new();
        let from = crate::graph::apply::add_node(
            &mut graph,
            None,
            "https://from.test/".into(),
            Default::default(),
        );
        let to = crate::graph::apply::add_node(
            &mut graph,
            None,
            "https://to.test/".into(),
            Default::default(),
        );
        let predicate =
            crate::workspace::iri(mere::profile::core::ids::REL_CONTAINMENT_USER_FOLDER);
        let edge = EdgeContribution {
            subject: "https://from.test/".into(),
            object: "https://to.test/".into(),
            predicate: predicate.into(),
            graph_scope: GraphScope::User,
            statement_id: Some("exact-containment-claim".into()),
            label: Some("folder membership".into()),
            provenance_iri: Some("urn:source:import".into()),
            first_asserted_ms: Some(10),
            asserted_at_ms: Some(11),
            withdrawn: None,
            basis: Default::default(),
        };

        assert!(import_edge(&mut graph, from, to, &edge));
        let snapshot = graph.to_snapshot();
        let persisted = snapshot
            .edges
            .iter()
            .find(|record| {
                record
                    .retained_assertions()
                    .iter()
                    .any(|statement| statement.statement_id == "exact-containment-claim")
            })
            .expect("imported canonical record");
        assert!(persisted.assertions.is_some());
        assert!(persisted.semantic.is_none());
        assert!(
            persisted
                .retained_assertions()
                .iter()
                .all(|record| crate::workspace::family_of(&record.predicate)
                    == mere::profile::core::ids::FAMILY_CONTAINMENT)
        );
        let statement = &persisted.retained_assertions()[0];
        assert_eq!(statement.first_asserted_ms, Some(10));
        assert_eq!(statement.asserted_at_ms, Some(11));
        assert_eq!(
            statement.provenance_iri.as_deref(),
            Some("urn:source:import")
        );
    }

    #[test]
    fn carried_surface_import_preserves_parallel_rows_and_traversals() {
        let mut graph = Graph::new();
        let from = crate::graph::apply::add_node(
            &mut graph,
            None,
            "https://from.test/".into(),
            Default::default(),
        );
        let to = crate::graph::apply::add_node(
            &mut graph,
            None,
            "https://to.test/".into(),
            Default::default(),
        );
        graph
            .declare_predicate("urn:predicate:surface", GraphStratum::Surface)
            .unwrap();
        let mut snapshot = graph.to_snapshot();
        let mut first = PersistedSurfaceEdge::from(PersistedEdge {
            assertions: Some(vec![PersistedSemanticStatement {
                statement_id: "held-one".into(),
                predicate: "urn:predicate:held".into(),
                label: Some("held".into()),
                basis: crate::types::AssertionBasis {
                    note: Some("held".into()),
                    ..Default::default()
                },
                graph_scope: GraphScope::User,
                provenance_iri: Some("urn:author:held".into()),
                asserted_at_ms: Some(10),
                first_asserted_ms: Some(10),
                withdrawn: None,
            }]),
            from_node_id: graph.get_node(from).unwrap().id.to_string(),
            to_node_id: graph.get_node(to).unwrap().id.to_string(),
            semantic: None,
            containment: None,
            imported: None,
            provenance: None,
        });
        first.traversal = Some(PersistedTraversalEdgeData {
            traversals: vec![PersistedTraversalRecord {
                id: uuid::Uuid::from_u128(11),
                timestamp_ms: 11,
                trigger: PersistedNavigationTrigger::LinkClick,
                recorded_by: "urn:test:recorder".into(),
                browsing_session: uuid::Uuid::from_u128(0x5e55),
            }],
            metrics: PersistedTraversalMetrics {
                total_navigations: 1,
                forward_navigations: 1,
                backward_navigations: 0,
                last_navigated_at: Some(11),
            },
        });
        let mut second = first.clone();
        second.assertions.as_mut().unwrap()[0].statement_id = "held-two".into();
        let traversal = second.traversal.as_mut().unwrap();
        traversal.traversals[0].timestamp_ms = 22;
        traversal.traversals[0].trigger = PersistedNavigationTrigger::Back;
        traversal.metrics.forward_navigations = 0;
        traversal.metrics.backward_navigations = 1;
        traversal.metrics.last_navigated_at = Some(22);
        snapshot.edges = vec![first.clone(), second.clone()];
        let mut graph = Graph::try_from_recorded_snapshot(&snapshot)
            .unwrap_or_else(|error| panic!("recorded load control failed: {error:?}"));
        let before = graph.to_snapshot().edges;
        assert!(
            before.contains(&first) && before.contains(&second),
            "recorded load control: first_match={}, second_match={}, restored={before:#?}, expected_first={first:#?}, expected_second={second:#?}",
            before.contains(&first),
            before.contains(&second),
        );
        for sub_kind in [
            crate::workspace::ids::REL_ARRANGEMENT_TILE_GROUP,
            crate::workspace::ids::REL_ARRANGEMENT_SPLIT_PAIR,
        ] {
            apply_graph_delta(
                &mut graph,
                GraphDelta::AssertRelation {
                    from,
                    to,
                    relation: crate::graph::RelationClaim::of(sub_kind),
                    asserter_iri: "urn:author:layout".into(),
                },
            );
        }
        let before = graph.to_snapshot().edges;
        let before_payloads: Vec<_> = graph
            .edges_between_undirected(from, to)
            .map(|(_, payload)| payload.clone())
            .collect();
        assert_eq!(
            before_payloads[0]
                .held_predicates(crate::workspace::ids::FAMILY_ARRANGEMENT)
                .len(),
            2
        );
        let incoming = EdgeContribution {
            subject: "https://from.test/".into(),
            predicate: "urn:predicate:surface".into(),
            object: "https://to.test/".into(),
            graph_scope: GraphScope::User,
            statement_id: Some("incoming".into()),
            label: None,
            provenance_iri: Some("urn:author:incoming".into()),
            first_asserted_ms: None,
            asserted_at_ms: None,
            withdrawn: None,
            basis: Default::default(),
        };
        assert!(import_edge(&mut graph, from, to, &incoming));
        let after_payloads: Vec<_> = graph
            .edges_between_undirected(from, to)
            .map(|(_, payload)| payload.clone())
            .collect();
        assert_eq!(
            after_payloads[0], before_payloads[0],
            "retain the existing first-arc priority and session arrangements"
        );
        for held in before_payloads {
            assert!(
                after_payloads.contains(&held),
                "lost complete live Surface payload: {held:?}"
            );
        }
        let after = graph.to_snapshot().edges;
        assert_eq!(after.len(), before.len() + 1);
        for held in before {
            assert!(
                after.contains(&held),
                "lost complete Surface record: {held:?}"
            );
        }
        let statement = graph.find_semantic_statement("incoming").unwrap().1;
        assert_eq!(statement.provenance_iri, incoming.provenance_iri);
        assert_eq!(statement.asserted_at_ms, None);
        assert_eq!(statement.predicate, incoming.predicate);
        let before_retry = graph.to_snapshot();
        assert!(import_edge(&mut graph, from, to, &incoming));
        let mut after_retry = graph.to_snapshot();
        after_retry.timestamp_secs = before_retry.timestamp_secs;
        assert_eq!(
            serde_json::to_value(after_retry).unwrap(),
            serde_json::to_value(before_retry).unwrap()
        );
    }
}
