// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! P7's arrangement half through Graphshell's editor and Mere's ordinary RDF
//! export/import path. The engine stores assertions; the host authors them.

use super::*;
use crate::mere_host::{FIXTURE_DEVICE_TWO_ADDRESS, FIXTURE_PERSONA_ADDRESS, fixture_handlers};
use incipit_session::access::AccessContext;
use kernel::graph::apply::{self, GraphDelta};
use kernel::graph::{Graph, RelationClaim};
use mere::model::{GraphScope, RelationSelector};
use mere::projection::RdfSource;
use muniment::MemoryBackend;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

const NAMED_GRAPH: &str = "urn:graph:graphshell:p7-layout";

fn host() -> MereHost<MemoryBackend> {
    MereHost::empty(
        MemoryBackend::new(),
        SelectedPersonaRef {
            persona: FIXTURE_PERSONA_ADDRESS.to_string(),
            profile: "profile:graphshell-p7-layout".to_string(),
        },
        fixture_handlers(),
        AccessContext {
            persona: FIXTURE_PERSONA_ADDRESS.to_string(),
            device: FIXTURE_DEVICE_TWO_ADDRESS.to_string(),
            at_ms: 3_000,
        },
    )
}

fn address(n: u128) -> String {
    format!("https://p7-layout.test/{n}")
}

fn node(n: u128) -> CapturedDelta {
    let address = address(n);
    CapturedDelta::ReplayAddNodeWithIdIfMissing {
        id: Graph::node_namespace_id(&address).to_string(),
        url: address,
        position: [0.0, 0.0],
    }
}

fn key(graph: &Graph, n: u128) -> NodeKey {
    graph
        .get_node_key_by_id(Graph::node_namespace_id(&address(n)))
        .expect("the arrangement endpoint is in the graph")
}

type RelationRow = (Uuid, Uuid, String);

fn arrangement_rows(graph: &Graph) -> BTreeSet<RelationRow> {
    graph
        .arrangement_edges()
        .map(|edge| {
            (
                graph.get_node(edge.from).expect("source endpoint").id,
                graph.get_node(edge.to).expect("target endpoint").id,
                kernel::workspace::iri(edge.predicate).to_owned(),
            )
        })
        .collect()
}

fn containment_rows(graph: &Graph) -> BTreeSet<RelationRow> {
    graph
        .containment_edges()
        .map(|edge| {
            (
                graph.get_node(edge.from).expect("source endpoint").id,
                graph.get_node(edge.to).expect("target endpoint").id,
                kernel::workspace::iri(edge.predicate).to_owned(),
            )
        })
        .collect()
}

fn node_identities(graph: &Graph) -> BTreeSet<(Uuid, String)> {
    graph
        .to_snapshot()
        .nodes
        .into_iter()
        .map(|node| {
            (
                Uuid::parse_str(&node.node_id).expect("canonical surface id"),
                node.address.as_url_str().to_owned(),
            )
        })
        .collect()
}

fn display_rows(graph: &Graph, rows: &BTreeSet<RelationRow>) -> Vec<String> {
    let addresses: BTreeMap<_, _> = node_identities(graph).into_iter().collect();
    rows.iter()
        .map(|(from, to, predicate)| {
            format!(
                "{} --{predicate}--> {}",
                addresses.get(from).expect("source address"),
                addresses.get(to).expect("target address"),
            )
        })
        .collect()
}

fn dataset(graph: &Graph) -> BTreeSet<String> {
    graph
        .held_quads()
        .chain(graph.withdrawn_reifier_quads())
        .map(|quad| quad.to_string())
        .collect()
}

fn held_dataset(graph: &Graph) -> BTreeSet<String> {
    graph.held_quads().map(|quad| quad.to_string()).collect()
}

fn named_graph_rows(graph: &Graph) -> BTreeSet<String> {
    dataset(graph)
        .into_iter()
        .filter(|quad| quad.contains(NAMED_GRAPH))
        .collect()
}

fn export_and_reopen(graph: &Graph, with_history: bool) -> Graph {
    let trig = if with_history {
        mere::to_trig_with_history(graph)
    } else {
        mere::to_trig(graph)
    }
    .expect("Mere serializes the Graphshell graph");
    let envelope = mere::from_trig_envelope(&trig, "graphshell-p7-arrangement")
        .expect("Mere parses its TriG export with exact import evidence");
    let mut reopened = Graph::new();
    let outcome = kernel::rdf::apply_import(&mut reopened, &envelope);
    assert_eq!(outcome.edges_skipped, 0, "every exported edge is admitted");
    assert_eq!(
        outcome.edges_asserted,
        envelope.contribution().edges.len(),
        "each imported statement retains its carried identity and metadata"
    );
    reopened
}

#[test]
fn graphshell_arrangement_round_trips_through_engine_trig_and_fresh_import() {
    let mut host = host();
    host.apply_edits((1..=6).map(node).collect()).unwrap();
    let cursor_before_edit = host.graph_session().journal().live_cursor();

    let authored = host
        .mutate_product_graph(|graph| {
            let root = key(graph, 1);
            let left = key(graph, 2);
            let right = key(graph, 3);
            let page_a = key(graph, 4);
            let page_b = key(graph, 5);
            let page_c = key(graph, 6);
            let links = [
                (
                    root,
                    left,
                    kernel::workspace::ids::REL_ARRANGEMENT_FRAME_MEMBER,
                ),
                (
                    root,
                    right,
                    kernel::workspace::ids::REL_ARRANGEMENT_FRAME_MEMBER,
                ),
                (
                    left,
                    page_a,
                    kernel::workspace::ids::REL_ARRANGEMENT_TILE_GROUP,
                ),
                (
                    left,
                    page_b,
                    kernel::workspace::ids::REL_ARRANGEMENT_TILE_GROUP,
                ),
                (
                    right,
                    page_c,
                    kernel::workspace::ids::REL_ARRANGEMENT_TILE_GROUP,
                ),
                (
                    page_a,
                    page_b,
                    kernel::workspace::ids::REL_ARRANGEMENT_SPLIT_PAIR,
                ),
                (
                    left,
                    page_a,
                    mere::profile::core::ids::REL_CONTAINMENT_COLLECTION_MEMBER,
                ),
            ];
            let results: Vec<_> = links
                .into_iter()
                .map(|(from, to, predicate)| {
                    apply::assert_relation(graph, from, to, RelationClaim::of(predicate))
                })
                .collect();
            kernel::graph::apply::assert_semantic_relation_in_scope(
                graph,
                page_a,
                page_c,
                mere::profile::core::iri(mere::profile::core::ids::REL_CITES),
                Some("same workspace graph".into()),
                GraphScope::Custom(NAMED_GRAPH.into()),
            )
            .expect("the named-graph control is a valid Resource assertion");
            results
        })
        .unwrap();
    assert!(authored.iter().all(Option::is_some));
    assert!(
        host.graph_session().journal().live_cursor() > cursor_before_edit,
        "Graphshell's normal host edit path journals the arrangement"
    );

    let before = host.graph();
    let expected_arrangement = arrangement_rows(before);
    let expected_containment = containment_rows(before);
    assert_eq!(expected_arrangement.len(), 6);
    assert_eq!(expected_containment.len(), 1);
    for (_, _, predicate) in expected_arrangement
        .iter()
        .chain(expected_containment.iter())
    {
        assert_eq!(
            kernel::workspace::predicate_stratum(predicate),
            Some(mere::model::GraphStratum::Surface),
            "the loaded pack places layout relations on Surface: {predicate}"
        );
    }
    assert!(
        dataset(before)
            .iter()
            .any(|quad| quad.contains(NAMED_GRAPH))
    );

    let reopened = export_and_reopen(before, false);
    assert_eq!(node_identities(&reopened), node_identities(before));
    assert_eq!(arrangement_rows(&reopened), expected_arrangement);
    assert_eq!(containment_rows(&reopened), expected_containment);
    assert_eq!(held_dataset(&reopened), held_dataset(before));
    assert_eq!(reopened.withdrawn_reifier_quads().len(), 0);
    let history_reopened = export_and_reopen(before, true);
    assert_eq!(dataset(&history_reopened), dataset(before));
    let authored_dataset = dataset(before);
    let reopened_dataset = dataset(&reopened);
    let authored_only: Vec<_> = authored_dataset
        .difference(&reopened_dataset)
        .take(8)
        .cloned()
        .collect();
    let reopened_only: Vec<_> = reopened_dataset
        .difference(&authored_dataset)
        .take(8)
        .cloned()
        .collect();
    assert!(
        authored_dataset == reopened_dataset,
        "held and withdrawn quad dataset changed; authored-only sample={authored_only:#?}; reopened-only sample={reopened_only:#?}"
    );
    println!(
        "authored arrangement: {:#?}",
        display_rows(before, &expected_arrangement)
    );
    println!(
        "reopened arrangement: {:#?}",
        display_rows(&reopened, &expected_arrangement)
    );
    println!(
        "reopened core containment: {:#?}",
        display_rows(&reopened, &expected_containment)
    );
    println!(
        "preserved named graph: {NAMED_GRAPH} ({} held quads)",
        named_graph_rows(&reopened).len()
    );
    println!(
        "round-trip held/withdrawn quad count: {}",
        dataset(before).len()
    );

    // Loss control: remove one authored frame membership, then exercise the same
    // engine export and fresh-import path. The exact directed row must be lost.
    let mut lossy = before.clone();
    let root = key(&lossy, 1);
    let left = key(&lossy, 2);
    let predicate = kernel::workspace::iri(kernel::workspace::ids::REL_ARRANGEMENT_FRAME_MEMBER);
    let result = apply::apply_graph_delta(
        &mut lossy,
        GraphDelta::RetractRelations {
            from: root,
            to: left,
            selector: RelationSelector::predicate(predicate),
        },
    );
    assert!(matches!(
        result,
        kernel::graph::apply::GraphDeltaResult::EdgesRemoved(1)
    ));
    let lossy_reopened = export_and_reopen(&lossy, true);
    let removed = (
        Graph::node_namespace_id(&address(1)),
        Graph::node_namespace_id(&address(2)),
        kernel::workspace::iri(kernel::workspace::ids::REL_ARRANGEMENT_FRAME_MEMBER).to_owned(),
    );
    let expected_lossy: BTreeSet<_> = expected_arrangement
        .iter()
        .filter(|row| *row != &removed)
        .cloned()
        .collect();
    assert_eq!(arrangement_rows(&lossy_reopened), expected_lossy);
    assert_eq!(node_identities(&lossy_reopened), node_identities(before));
    assert_eq!(containment_rows(&lossy_reopened), expected_containment);
    assert_eq!(named_graph_rows(&lossy_reopened), named_graph_rows(before));
    assert_eq!(expected_lossy.len(), 5);
    assert_eq!(dataset(&lossy_reopened), dataset(&lossy));
    println!(
        "lossy control arrangement: {:#?}",
        display_rows(&lossy_reopened, &arrangement_rows(&lossy_reopened))
    );
}
