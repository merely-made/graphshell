// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::*;
use kernel::graph::apply::{GraphDelta, add_node, apply_graph_delta, assert_relation};
use kernel::graph::{NavigationTrigger, RelationClaim};
use kernel::workspace::{self, ids as workspace_ids};
use mere::model::coverage::{CoverageLayer, CoverageLimit};
use mere::model::{AssertionBasis, AssertionMethod};
use mere::model::{SemanticStatement, SemanticStatementSpec};
use mere::profile::core::ids as core_ids;
use mere::profile::intern::TermId;

pub(super) fn fixture() -> (Graph, [Uuid; 4]) {
    let mut graph = Graph::new();
    let ids = [1, 2, 3, 4].map(Uuid::from_u128);
    for (id, address) in ids.into_iter().zip([
        "https://source.test/",
        "https://target.test/",
        "https://source.test/",
        "https://target.test/",
    ]) {
        add_node(&mut graph, Some(id), address.into(), Default::default());
    }
    (graph, ids)
}

pub(super) fn assert(graph: &mut Graph, from: Uuid, to: Uuid, kind: TermId, author: &str) -> String {
    graph
        .try_assert_semantic_statement(
            graph.get_node_key_by_id(from).unwrap(),
            graph.get_node_key_by_id(to).unwrap(),
            SemanticStatementSpec {
                predicate: workspace::iri(kind).into(),
                label: Some(format!("claim by {author}")),
                basis: AssertionBasis::default(),
                graph_scope: GraphScope::Custom("urn:graph:review".into()),
                provenance_iri: Some(author.into()),
                asserted_at_ms: Some(17),
            },
        )
        .unwrap()
        .1
        .statement_id
}

/// The traversal family's name as link reading gives a legacy member.
pub(super) fn traversal_name() -> Option<&'static str> {
    workspace::terms()
        .get(workspace_ids::FAMILY_TRAVERSAL)
        .map(|entry| entry.display_label("en"))
}

pub(super) fn stored_assertion(
    graph: &mut Graph,
    from: Uuid,
    to: Uuid,
    id: &str,
    first: Option<u64>,
    last: Option<u64>,
) {
    stored_assertion_kind(graph, from, to, id, core_ids::REL_CITES, first, last);
}

pub(super) fn stored_assertion_kind(
    graph: &mut Graph,
    from: Uuid,
    to: Uuid,
    id: &str,
    kind: TermId,
    first: Option<u64>,
    last: Option<u64>,
) {
    graph
        .try_assert_persisted_semantic_statement(
            graph.get_node_key_by_id(from).unwrap(),
            graph.get_node_key_by_id(to).unwrap(),
            SemanticStatement {
                statement_id: id.into(),
                predicate: workspace::iri(kind).into(),
                label: Some(format!("note:{id}")),
                basis: AssertionBasis {
                    note: Some(format!("note:{id}")),
                    method: Some(AssertionMethod {
                        iri: "urn:method:extractor".into(),
                        version: Some("v3".into()),
                    }),
                    evidence: vec!["urn:evidence:b".into(), "urn:evidence:a".into()],
                },
                graph_scope: Default::default(),
                provenance_iri: Some("urn:asserter:history".into()),
                first_asserted_ms: first,
                asserted_at_ms: last,
                withdrawn: None,
            },
        )
        .unwrap();
}

#[test]
fn same_predicate_assertions_keep_exact_handles_and_attribution_without_mutation() {
    let (mut graph, [a, b, _, _]) = fixture();
    let alice = assert(&mut graph, a, b, core_ids::REL_CITES, "urn:author:alice");
    let bob = assert(&mut graph, a, b, core_ids::REL_CITES, "urn:author:bob");
    let before = serde_json::to_value(graph.to_snapshot()).unwrap();
    let inspected = inspect_link(&graph, LinkTarget::new(a, b)).unwrap();
    assert!(matches!(
        inspected.source,
        scenograph::link::LinkSource::Unavailable { .. }
    ));
    assert_eq!(inspected.records.len(), 1);
    let statements = &inspected.records[0].statements;
    assert_eq!(statements.len(), 2);
    assert_ne!(alice, bob);
    let first = inspect_statement(&graph, &alice).unwrap();
    let second = inspect_statement(&graph, &bob).unwrap();
    assert_eq!(first.statement.predicate, second.statement.predicate);
    assert_eq!(
        first.statement.provenance_iri.as_deref(),
        Some("urn:author:alice")
    );
    assert_eq!(
        second.statement.provenance_iri.as_deref(),
        Some("urn:author:bob")
    );
    assert_eq!(
        first.statement.graph_scope,
        GraphScope::Custom("urn:graph:review".into())
    );
    assert_eq!(first.statement.asserted_at_ms, Some(17));
    assert_eq!(serde_json::to_value(graph.to_snapshot()).unwrap(), before);
}

#[test]
fn verified_source_context_survives_the_graphshell_adapter_unchanged() {
    let (mut graph, [a, b, _, _]) = fixture();
    assert(&mut graph, a, b, core_ids::REL_CITES, "urn:author:alice");
    let source = scenograph::link::LinkSource::Available {
        binding: scenograph::SourceBinding {
            authority: "mere:test".into(),
            domain: "graph".into(),
            resource: "host-owned-graph".into(),
        },
        revision: scenograph::link::LinkSourceRevision::Available {
            revision: scenograph::PublicSourceRevision::new("public-r4"),
        },
    };

    let inspected =
        inspect_link_with_source(&graph, LinkTarget::new(a, b), source.clone()).unwrap();
    assert_eq!(inspected.source, source);
    assert_eq!(inspected.records.len(), 1);
}

#[test]
fn lifted_records_share_resource_owner_but_keep_distinct_displayed_access_pairs() {
    let (mut graph, [a, b, c, d]) = fixture();
    assert(&mut graph, a, b, core_ids::REL_CITES, "urn:author:alice");
    let ab = inspect_link(&graph, LinkTarget::new(a, b)).unwrap();
    let cd = inspect_link(&graph, LinkTarget::new(c, d)).unwrap();
    assert_eq!(ab.records[0].owner, cd.records[0].owner);
    assert_eq!(ab.records[0].statements, cd.records[0].statements);
    assert_ne!(ab.records[0].displayed_from, cd.records[0].displayed_from);
    assert_eq!(ab.records[0].owner.stratum, GraphStratum::Resource);
    assert_ne!(ab.records[0].owner.from.id, a);
    assert_eq!(
        linked_accesses(&graph, a)
            .unwrap()
            .iter()
            .map(|a| a.member)
            .collect::<Vec<_>>(),
        vec![b, d]
    );
}

#[test]
fn both_directions_and_both_strata_remain_distinct() {
    let (mut graph, [a, b, _, _]) = fixture();
    let source = assert(&mut graph, a, b, core_ids::REL_CITES, "urn:author:alice");
    let direct = assert(
        &mut graph,
        b,
        a,
        core_ids::REL_USER_GROUPED,
        "urn:author:bob",
    );
    let inspected = inspect_link(&graph, LinkTarget::new(b, a)).unwrap();
    assert_eq!(inspected.records.len(), 2);
    let content = inspected
        .records
        .iter()
        .find(|r| r.owner.stratum == GraphStratum::Resource)
        .unwrap();
    let surface = inspected
        .records
        .iter()
        .find(|r| r.owner.stratum == GraphStratum::Surface)
        .unwrap();
    assert_eq!((content.displayed_from, content.displayed_to), (a, b));
    assert_eq!((surface.displayed_from, surface.displayed_to), (b, a));
    assert_eq!((surface.owner.from.id, surface.owner.to.id), (b, a));
    assert_eq!(content.statements[0].statement_id, source);
    assert_eq!(surface.statements[0].statement_id, direct);
    assert_eq!(
        inspect_statement(&graph, &direct).unwrap().owner,
        surface.owner
    );
}

#[test]
fn parallel_buckets_and_self_links_are_not_dropped_or_double_counted() {
    let (mut graph, [a, b, _, _]) = fixture();
    let id = assert(&mut graph, a, b, core_ids::REL_CITES, "urn:author:alice");
    let owner = inspect_statement(&graph, &id).unwrap().owner;
    let edge = graph
        .to_snapshot()
        .resource_edges
        .into_iter()
        .find(|edge| {
            edge.retained_assertions()
                .iter()
                .any(|statement| statement.statement_id == id)
        })
        .expect("the authored assertion is retained in its Resource bucket");
    let mut second = edge.clone();
    let statement = &mut second.retained_assertions_mut()[0];
    statement.statement_id = "urn:statement:parallel".into();
    statement.provenance_iri = Some("urn:author:bob".into());
    apply_graph_delta(
        &mut graph,
        GraphDelta::ReplaySetResourceEdgesByIds {
            from_resource_id: owner.from.id,
            to_resource_id: owner.to.id,
            edges: vec![edge, second],
        },
    );
    assert_eq!(
        inspect_link(&graph, LinkTarget::new(a, b))
            .unwrap()
            .records
            .len(),
        2
    );
    assert(
        &mut graph,
        a,
        a,
        core_ids::REL_USER_GROUPED,
        "urn:author:alice",
    );
    let looped = inspect_link(&graph, LinkTarget::new(a, a)).unwrap();
    assert_eq!(looped.records.len(), 1);
    assert_eq!(
        (
            looped.records[0].displayed_from,
            looped.records[0].displayed_to
        ),
        (a, a)
    );
    assert_eq!(
        linked_accesses(&graph, a)
            .unwrap()
            .iter()
            .filter(|s| s.member == a)
            .count(),
        1
    );
}

#[test]
fn session_sidecar_projection_preserves_its_canonical_assertion() {
    let (mut graph, [a, b, _, _]) = fixture();
    let from = graph.get_node_key_by_id(a).unwrap();
    let to = graph.get_node_key_by_id(b).unwrap();
    assert_relation(
        &mut graph,
        from,
        to,
        RelationClaim::of(workspace_ids::REL_ARRANGEMENT_SPLIT_PAIR),
    );
    let inspected = inspect_link(&graph, LinkTarget::new(a, b)).unwrap();
    assert_eq!(inspected.records.len(), 1);
    let record = &inspected.records[0];
    let canonical = graph
        .get_edge(graph.find_edge_key(from, to).unwrap())
        .unwrap()
        .assertions()
        .iter()
        .find(|statement| {
            statement.predicate == workspace::iri(workspace_ids::REL_ARRANGEMENT_SPLIT_PAIR)
        })
        .expect("the session Arrangement claim has an exact runtime assertion");
    assert_eq!(record.statements.len(), 1);
    assert_eq!(record.statements[0].statement_id, canonical.statement_id);
    assert_eq!(record.statements[0].predicate, canonical.predicate);
    assert!(!workspace::vocabulary().is_semantic(&record.statements[0].predicate));
    assert_eq!(
        record.statements[0].provenance_iri,
        canonical.provenance_iri
    );
    assert_eq!(
        record.statements[0].asserted_at_ms,
        canonical.asserted_at_ms
    );
    assert_eq!(
        record.statements[0].first_asserted_ms,
        canonical.first_asserted_ms
    );
    assert!(
        graph.to_snapshot().edges.iter().all(|edge| {
            edge.retained_assertions()
                .iter()
                .all(|statement| statement.statement_id != canonical.statement_id)
        }),
        "durable snapshots still omit session SplitPair assertions"
    );
    assert_eq!(record.owner.stratum, GraphStratum::Surface);
    assert!(
        record.families.is_empty(),
        "Arrangement is represented by its exact assertion"
    );
    assert_eq!(
        canonical.predicate,
        workspace::iri(workspace_ids::REL_ARRANGEMENT_SPLIT_PAIR)
    );
}

#[test]
fn mixed_family_data_preserves_canonical_assertions_events_and_aggregates() {
    let (mut graph, [a, b, _, _]) = fixture();
    let from = graph.get_node_key_by_id(a).unwrap();
    let to = graph.get_node_key_by_id(b).unwrap();
    for id in [
        core_ids::REL_CONTAINMENT_NOTEBOOK_SECTION,
        core_ids::REL_IMPORTED_SESSION_IMPORT,
        core_ids::REL_PROVENANCE_COPIED_FROM,
    ] {
        assert_relation(&mut graph, from, to, RelationClaim::of(id));
    }
    apply_graph_delta(
        &mut graph,
        GraphDelta::AppendTraversal {
            from,
            to,
            trigger: NavigationTrigger::LinkClick,
            timestamp_ms: Some(42),
        },
    );
    let inspected = inspect_link(&graph, LinkTarget::new(a, b)).unwrap();
    let snapshot = graph.to_snapshot();
    let canonical_ids: BTreeSet<_> = snapshot
        .edges
        .iter()
        .flat_map(|edge| edge.retained_assertions())
        .map(|statement| statement.statement_id.as_str())
        .collect();
    let statements: Vec<_> = inspected
        .records
        .iter()
        .flat_map(|record| &record.statements)
        .collect();
    assert_eq!(statements.len(), 3);
    assert!(statements.iter().all(|statement| {
        !workspace::vocabulary().is_semantic(&statement.predicate)
            && canonical_ids.contains(statement.statement_id.as_str())
    }));
    let families: Vec<_> = inspected
        .records
        .iter()
        .flat_map(|record| &record.families)
        .collect();
    for kind in [
        core_ids::REL_CONTAINMENT_NOTEBOOK_SECTION,
        core_ids::REL_IMPORTED_SESSION_IMPORT,
        core_ids::REL_PROVENANCE_COPIED_FROM,
    ] {
        assert_eq!(
            statements
                .iter()
                .filter(|statement| statement.predicate == workspace::iri(kind))
                .count(),
            1
        );
    }
    assert!(
        families
            .iter()
            .all(|family| Some(family.family.as_str()) == traversal_name()),
        "only event-shaped Traversal retains a legacy summary"
    );
    let traversal = &families
        .iter()
        .find(|held| Some(held.family.as_str()) == traversal_name())
        .unwrap()
        .data;
    assert_eq!(
        traversal["traversals"],
        json!([{"timestamp_ms": 42, "trigger": NavigationTrigger::LinkClick.iri()}])
    );
    assert_eq!(traversal["metrics"]["total_navigations"], 1);
    assert_eq!(traversal["metrics"]["forward_navigations"], 1);
    assert_eq!(traversal["metrics"]["backward_navigations"], 0);
    assert_eq!(traversal["metrics"]["last_navigated_at"], 42);
}

