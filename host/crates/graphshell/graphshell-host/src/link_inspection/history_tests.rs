// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use std::collections::BTreeSet;

use super::tests::{assert, fixture, stored_assertion, stored_assertion_kind, traversal_name};
use super::*;
use kernel::graph::apply::{GraphDelta, add_node, apply_graph_delta};
use kernel::workspace::{self, ids as workspace_ids};
use mere::model::coverage::{CoverageLayer, CoverageLimit};
use mere::model::{AssertionBasis, GraphScope, SemanticStatement};
use mere::profile::core::ids as core_ids;
use serde_json::json;
fn exact_assertion_survives_rebinding_but_missing_targets_never_retarget() {
    let (mut graph, [a, b, _, _]) = fixture();
    let id = assert(&mut graph, a, b, core_ids::REL_CITES, "urn:author:alice");
    let held = inspect_statement(&graph, &id).unwrap();
    let key = graph.get_node_key_by_id(a).unwrap();
    apply_graph_delta(
        &mut graph,
        GraphDelta::NavigateNode {
            key,
            url: "https://new.test/".into(),
        },
    );
    assert!(
        inspect_link(&graph, LinkTarget::new(a, b))
            .unwrap()
            .records
            .is_empty()
    );
    assert_eq!(inspect_statement(&graph, &id).unwrap(), held);
    assert!(graph.retract_assertion(&id));
    assert(&mut graph, a, b, core_ids::REL_CITES, "urn:author:alice");
    assert!(inspect_statement(&graph, &id).is_err());
    apply_graph_delta(&mut graph, GraphDelta::RemoveNode { key });
    add_node(
        &mut graph,
        Some(Uuid::from_u128(99)),
        "https://new.test/".into(),
        Default::default(),
    );
    assert!(inspect_link(&graph, LinkTarget::new(a, b)).is_err());
    assert!(linked_accesses(&graph, a).is_err());
}

#[test]
fn missing_bindings_and_scoped_coverage_are_disclosed() {
    let (mut graph, [a, b, c, _]) = fixture();
    let resource = graph
        .shown_resource_id(graph.get_node_key_by_id(a).unwrap())
        .unwrap();
    let mut source = CoverageLimit::new(CoverageLayer::Residency, "more assertions may exist");
    source.resources.push(resource);
    let mut sibling = CoverageLimit::new(CoverageLayer::Disclosure, "another access is partial");
    sibling.surfaces.push(c);
    let mut unrelated = CoverageLimit::new(CoverageLayer::Residency, "unrelated");
    unrelated.resources.push(Uuid::from_u128(99));
    let global = CoverageLimit::new(CoverageLayer::Synchronization, "offline");
    graph.set_known_coverage(CoverageNote {
        limits: vec![source.clone(), sibling.clone(), unrelated, global.clone()],
    });
    assert_eq!(
        inspect_link(&graph, LinkTarget::new(a, b))
            .unwrap()
            .coverage
            .limits,
        vec![source, sibling, global]
    );
    apply_graph_delta(
        &mut graph,
        GraphDelta::ReplaySetShownResourceById {
            surface_id: a,
            resource_id: None,
        },
    );
    let inspected = inspect_link(&graph, LinkTarget::new(a, b)).unwrap();
    assert_eq!(inspected.notes.len(), 1);
    assert!(inspected.records.is_empty());
}

#[test]
fn stable_bundle_and_statement_targets_roundtrip_through_graph_snapshot() {
    let (mut graph, [a, b, _, _]) = fixture();
    let id = assert(&mut graph, a, b, core_ids::REL_CITES, "urn:author:alice");
    assert(&mut graph, a, b, core_ids::REL_CITES, "urn:author:bob");
    let target = LinkTarget::new(a, b);
    let inspected = inspect_link(&graph, target).unwrap();
    let exact = inspect_statement(&graph, &id).unwrap();
    let reopened = Graph::from_snapshot(&graph.to_snapshot());
    assert_eq!(inspect_link(&reopened, target).unwrap(), inspected);
    assert_eq!(inspect_statement(&reopened, &id).unwrap(), exact);
    assert_eq!(
        serde_json::from_value::<LinkInspection>(serde_json::to_value(&inspected).unwrap())
            .unwrap(),
        inspected
    );
}

#[test]
fn history_is_opt_in_preserves_lifecycle_and_sorts_undated_entries_last() {
    let (mut graph, [a, b, _, _]) = fixture();
    stored_assertion(&mut graph, a, b, "z-undated", None, None);
    stored_assertion(&mut graph, a, b, "c-held", Some(20), Some(24));
    stored_assertion(&mut graph, a, b, "b-held", Some(10), Some(15));
    stored_assertion(&mut graph, a, b, "a-withdrawn", Some(10), Some(18));
    let from = graph.get_node_key_by_id(a).unwrap();
    let to = graph.get_node_key_by_id(b).unwrap();
    assert!(graph.apply_imported_semantic_withdrawal_for_pair(
        from,
        to,
        "a-withdrawn",
        Some(25),
        Some("urn:withdrawer:reviewer".into()),
    ));

    // The existing inspector contract remains held-only.
    let held = inspect_link(&graph, LinkTarget::new(a, b)).unwrap();
    let held_ids: Vec<_> = held.records[0]
        .statements
        .iter()
        .map(|statement| statement.statement_id.as_str())
        .collect();
    assert_eq!(held_ids, ["b-held", "c-held", "z-undated"]);
    assert!(inspect_statement(&graph, "a-withdrawn").is_err());

    let history = inspect_link_history(&graph, LinkTarget::new(a, b)).unwrap();
    assert!(matches!(
        history.source,
        scenograph::link::LinkSource::Unavailable { .. }
    ));
    let ids: Vec<_> = history
        .entries
        .iter()
        .map(|entry| entry.assertion.id.as_str())
        .collect();
    assert_eq!(ids, ["a-withdrawn", "b-held", "c-held", "z-undated"]);

    let withdrawn = &history.entries[0].assertion;
    assert_eq!(withdrawn.first_asserted_ms, Some(10));
    assert_eq!(withdrawn.asserted_at_ms, Some(18));
    assert_eq!(
        withdrawn.withdrawn,
        Some(scenograph::link::LinkWithdrawal {
            at_ms: Some(25),
            by: Some("urn:withdrawer:reviewer".into()),
        })
    );
    assert_eq!(withdrawn.basis.note.as_deref(), Some("note:a-withdrawn"));
    assert_eq!(
        withdrawn
            .basis
            .method
            .as_ref()
            .map(|method| method.iri.as_str()),
        Some("urn:method:extractor")
    );
    assert_eq!(
        withdrawn.basis.evidence,
        ["urn:evidence:b", "urn:evidence:a"]
    );
    assert_eq!(history.entries[1].assertion.first_asserted_ms, Some(10));
    assert_eq!(history.entries[2].assertion.first_asserted_ms, Some(20));
    assert_eq!(history.entries[3].assertion.first_asserted_ms, None);
}

#[test]
fn exact_containment_ids_are_independently_inspectable_and_withdrawable() {
    let (mut graph, [a, b, _, _]) = fixture();
    let predicate = workspace::iri(core_ids::REL_CONTAINMENT_COLLECTION_MEMBER).to_owned();
    for (id, author) in [
        ("collection-claim-a", "urn:author:a"),
        ("collection-claim-b", "urn:author:b"),
    ] {
        graph
            .try_assert_persisted_relation_statement(
                graph.get_node_key_by_id(a).unwrap(),
                graph.get_node_key_by_id(b).unwrap(),
                SemanticStatement {
                    statement_id: id.into(),
                    predicate: predicate.clone(),
                    label: None,
                    basis: AssertionBasis {
                        note: Some(format!("independent {id}")),
                        ..Default::default()
                    },
                    graph_scope: GraphScope::Custom("urn:collection:owners".into()),
                    provenance_iri: Some(author.into()),
                    first_asserted_ms: Some(30),
                    asserted_at_ms: Some(31),
                    withdrawn: None,
                },
            )
            .unwrap();
    }
    let before = inspect_link(&graph, LinkTarget::new(a, b)).unwrap();
    let ids = before.records[0]
        .statements
        .iter()
        .map(|statement| statement.statement_id.as_str())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        ids,
        BTreeSet::from(["collection-claim-a", "collection-claim-b"])
    );
    assert_eq!(before.records[0].statements[0].predicate, predicate);

    graph.retract_assertion("collection-claim-b");
    assert!(inspect_statement(&graph, "collection-claim-a").is_ok());
    assert!(inspect_statement(&graph, "collection-claim-b").is_err());
    let history = inspect_link_history(&graph, LinkTarget::new(a, b)).unwrap();
    let retained = history
        .entries
        .iter()
        .filter(|entry| entry.assertion.predicate == predicate)
        .collect::<Vec<_>>();
    assert_eq!(retained.len(), 2);
    assert!(
        retained
            .iter()
            .any(|entry| entry.assertion.id == "collection-claim-b")
    );
}

#[test]
fn held_inspection_omits_surface_and_resource_tombstone_only_buckets() {
    let (mut graph, [a, b, _, _]) = fixture();
    stored_assertion_kind(
        &mut graph,
        a,
        b,
        "surface-tombstone",
        core_ids::REL_USER_GROUPED,
        Some(10),
        Some(15),
    );
    stored_assertion_kind(
        &mut graph,
        a,
        b,
        "resource-tombstone",
        core_ids::REL_CITES,
        Some(20),
        Some(25),
    );
    let from = graph.get_node_key_by_id(a).unwrap();
    let to = graph.get_node_key_by_id(b).unwrap();
    assert!(graph.apply_imported_semantic_withdrawal_for_pair(
        from,
        to,
        "surface-tombstone",
        Some(30),
        Some("urn:withdrawer:surface".into()),
    ));
    assert!(graph.apply_imported_semantic_withdrawal_for_pair(
        from,
        to,
        "resource-tombstone",
        Some(31),
        Some("urn:withdrawer:resource".into()),
    ));

    let target = LinkTarget::new(a, b);
    let held = inspect_link(&graph, target).unwrap();
    assert!(held.records.is_empty());

    let history = inspect_link_history(&graph, target).unwrap();
    let mut entries: Vec<_> = history
        .entries
        .iter()
        .map(|entry| (entry.assertion.id.as_str(), entry.owner.stratum))
        .collect();
    entries.sort_by_key(|(id, _)| *id);
    assert_eq!(
        entries,
        [
            ("resource-tombstone", GraphStratum::Resource),
            ("surface-tombstone", GraphStratum::Surface),
        ]
    );
}

/// An inspection serialized before L7 named `recognized_sub_kind` and a
/// family by enum name; it still reads, the hint ignored (declared-lens D17).
#[test]
fn an_inspection_record_written_before_l7_still_reads() {
    let old = json!({
        "statement_id": "urn:statement:old",
        "predicate": workspace::iri(core_ids::REL_CITES),
        "recognized_sub_kind": "Cites",
        "label": null,
        "graph_scope": serde_json::to_value(GraphScope::Default).unwrap(),
        "provenance_iri": null,
        "asserted_at_ms": null,
    });
    let held: HeldStatement = serde_json::from_value(old).unwrap();
    assert_eq!(workspace::id(&held.predicate), Some(core_ids::REL_CITES));
    let family: HeldFamily =
        serde_json::from_value(json!({"family": "Traversal", "data": {}})).unwrap();
    assert_eq!(Some(family.family.as_str()), traversal_name());
}
