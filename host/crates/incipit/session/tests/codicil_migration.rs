// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! pandect's codicil migration tests (Mere 675fd8111,
//! `graph_codicil_p6_migration_tests.rs`) over incipit-graph's snapshot,
//! which they test (engine split D272).

//! Focused codicil input compatibility for the assertion-record snapshot schema.

use incipit_session::graph_codicil::*;
use kernel::graph::Graph;
use pandect::graph_placement::PlacementProfile;

#[path = "common/codicil.rs"]
mod common;
use common::*;
use eidetic::{
    BlobSource, PrivacyClass, SchemaRef, Timestamp, TrustEnvelope, TypedPayload, save_typed_sealed,
};
use euclid::default::Point2D;
use kernel::graph::apply::assert_relation;
use kernel::graph::fixtures::GraphFixtures;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Stores a deliberately pre-v4 JSON value under its historical schema tag.
/// The typed layer is JSON for graph codicils, so this tests the admitted bytes
/// instead of manufacturing an unrelated positional binary archive.
#[derive(Debug, Serialize, Deserialize)]
#[serde(transparent)]
struct HistoricalJson(Value);

impl TypedPayload for HistoricalJson {
    fn schema_ref() -> SchemaRef {
        v3_profiled_graph_snapshot_schema_ref()
    }
}

fn historical_v3_profiled_json(mut value: Value, from: &str, to: &str) -> Value {
    let snapshot = value
        .get_mut("snapshot")
        .expect("profiled codicil has flattened snapshot field");
    snapshot.as_object_mut().unwrap().remove("assertion_schema");
    for column in ["edges", "resource_edges"] {
        let Some(edges) = snapshot.get_mut(column).and_then(Value::as_array_mut) else {
            continue;
        };
        for edge in edges {
            edge.as_object_mut()
                .expect("persisted edge is an object")
                .remove("assertions");
            if edge["from_node_id"] == from && edge["to_node_id"] == to {
                edge["containment"] = serde_json::json!({ "sub_kinds": ["UserFolder"] });
            }
        }
    }
    value
}

fn relation_graph() -> (Graph, String, String) {
    let mut graph = Graph::new();
    let from = graph.add_node("https://codicil-a.example/".into(), Point2D::new(1.0, 2.0));
    let to = graph.add_node("https://codicil-b.example/".into(), Point2D::new(3.0, 4.0));
    assert_relation(
        &mut graph,
        from,
        to,
        kernel::graph::RelationClaim::of(mere::profile::core::ids::REL_CONTAINMENT_USER_FOLDER),
    )
    .expect("legacy sidecar edge");
    let from_id = graph.get_node(from).unwrap().id.to_string();
    let to_id = graph.get_node(to).unwrap().id.to_string();
    (graph, from_id, to_id)
}

#[test]
fn a_v3_json_codicil_with_family_sidecars_is_refused_by_name() {
    pollster::block_on(async {
        let (graph, from, to) = relation_graph();
        let mut store = muniment::MemoryBackend::default();
        let profiled: ProfiledGraphCodicil<Graph> = ProfiledGraphCodicil {
            codicil: GraphCodicil {
                snapshot: graph.to_snapshot(),
                facets: graph.facets().clone(),
                sessions: Vec::new(),
            },
            placement: Some(PlacementProfile::RecordedStrataV1),
        };
        let old_json =
            historical_v3_profiled_json(serde_json::to_value(profiled).unwrap(), &from, &to);
        let old_id = save_typed_sealed(
            &mut store,
            None,
            &HistoricalJson(old_json),
            Vec::<BlobSource>::new(),
            PrivacyClass::LocalOnly,
            graph_codicil_provenance(Timestamp(1)),
            TrustEnvelope::self_asserted(),
            Timestamp(1),
        )
        .await
        .unwrap();

        let old_manifest = eidetic::manifest::load_manifest(&mut store, old_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(old_manifest.schema, v3_profiled_graph_snapshot_schema_ref());

        // Its relation names a family and sub-kind, as engines wrote before
        // L7: refused by name, not upgraded (long-runs D82).
        let error = match open_codicil_as_session(&mut store, old_id).await {
            Err(error) => format!("{error:?}"),
            Ok(_) => panic!("a pre-L7 codicil is refused"),
        };
        assert!(
            error.contains(
                "in an old form this build does not read (relations named by family and sub-kind)"
            ),
            "{error}"
        );
    });
}

#[test]
fn schema_ids_keep_v1_v2_v3_inputs_distinct_from_v4_outputs() {
    assert_ne!(graph_snapshot_schema_ref(), v2_graph_snapshot_schema_ref());
    assert_ne!(
        graph_snapshot_schema_ref(),
        v3_profiled_graph_snapshot_schema_ref()
    );
    assert_ne!(
        profiled_graph_snapshot_schema_ref(),
        v3_profiled_graph_snapshot_schema_ref()
    );
    assert_eq!(GRAPH_SNAPSHOT_SCHEMA_ID, b"mere.graph-snapshot/v4");
}
