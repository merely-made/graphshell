// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::CapturedDelta;
use crate::graph::{Graph, RelationClaim, replay_captured_deltas_onto};
use crate::workspace::{self, ids as ws};
use mere::profile::core::ids;
use uuid::Uuid;

/// Captured deltas as engines before L7 wrote them, the assertion by family
/// and sub-kind name with the retired decay slot (JSON); the binary forms are
/// the same deltas written in today's shape (declared-lens D17).
const LEGACY_JSON: &[u8] = include_bytes!("fixtures/captured-with-decay.json");
const LEGACY_POSTCARD: &[u8] = include_bytes!("fixtures/captured-with-decay.postcard");
const LEGACY_RKYV: &[u8] = include_bytes!("fixtures/captured-with-decay.rkyv");

fn claim(delta: &CapturedDelta) -> &RelationClaim {
    match delta {
        CapturedDelta::ReplayAssertRelationByIds { relation, .. } => relation,
        other => panic!("not an assertion: {other:?}"),
    }
}

fn assert_cleaned_fixture(deltas: &[CapturedDelta]) {
    assert_eq!(deltas.len(), 9);
    for delta in &deltas[..4] {
        assert_eq!(
            claim(delta),
            &RelationClaim::with_label(ids::REL_CITES, Some("historical reason".into()))
        );
    }
    for (delta, id) in deltas[4..8].iter().zip([
        ids::REL_CONTAINMENT_URL_PATH,
        ws::REL_ARRANGEMENT_FRAME_MEMBER,
        ids::REL_IMPORTED_BOOKMARK_FOLDER,
        ids::REL_PROVENANCE_CLIPPED_FROM,
    ]) {
        assert_eq!(claim(delta), &RelationClaim::of(id));
    }
    assert!(matches!(
        &deltas[8],
        CapturedDelta::ReplaySetNodeTitleById { title, .. }
            if title == "sentinel after old assertion fields"
    ));
}

#[test]
fn baseline_json_postcard_and_rkyv_captured_deltas_decode_without_decay() {
    let json: Vec<CapturedDelta> = serde_json::from_slice(LEGACY_JSON).expect("legacy JSON");
    let postcard: Vec<CapturedDelta> = postcard::from_bytes(LEGACY_POSTCARD).expect("postcard");
    let mut aligned = rkyv::util::AlignedVec::<16>::new();
    aligned.extend_from_slice(LEGACY_RKYV);
    let archived: Vec<CapturedDelta> =
        rkyv::from_bytes::<Vec<CapturedDelta>, rkyv::rancor::Error>(&aligned)
            .expect("rkyv archive");

    assert_cleaned_fixture(&json);
    assert_cleaned_fixture(&postcard);
    assert_cleaned_fixture(&archived);
    assert_eq!(postcard, json);
    assert_eq!(archived, json);

    let rewritten = postcard::to_allocvec(&json).expect("rewrite positional journal");
    assert_eq!(rewritten, LEGACY_POSTCARD);
    let rewritten = rkyv::to_bytes::<rkyv::rancor::Error>(&json).expect("rewrite archive");
    assert_eq!(
        rkyv::from_bytes::<Vec<CapturedDelta>, rkyv::rancor::Error>(&rewritten).unwrap(),
        json
    );
}

#[test]
fn legacy_json_assertion_replays_and_new_captured_json_omits_decay() {
    let legacy: Vec<CapturedDelta> = serde_json::from_slice(LEGACY_JSON).expect("legacy JSON");
    let from_id = Uuid::from_u128(1);
    let to_id = Uuid::from_u128(2);
    let mut graph = Graph::new();
    let from = graph.add_node_with_id(from_id, "https://from.test/".into(), Default::default());
    graph.add_node_with_id(to_id, "https://to.test/".into(), Default::default());

    let relation_rows = legacy.iter().take(4).cloned();
    let with_sentinel = relation_rows.chain(std::iter::once(legacy[8].clone()));
    replay_captured_deltas_onto(&mut graph, with_sentinel);
    let key = graph
        .find_edge_key(from, graph.get_node_key_by_id(to_id).unwrap())
        .unwrap();
    let statements = graph.get_edge(key).unwrap().semantic_statements();
    assert_eq!(
        statements.len(),
        1,
        "legacy decay values do not split claims"
    );
    assert_eq!(statements[0].label.as_deref(), Some("historical reason"));
    assert_eq!(
        graph.get_node(from).unwrap().title,
        "sentinel after old assertion fields",
        "replay continues past the legacy assertion shape"
    );

    // New entries drop the old assertion shape and name the predicate by
    // UUIDv5, and by IRI too off the core pack (declared-lens D28).
    let value = serde_json::to_value(&legacy[0]).expect("serialize current captured JSON");
    let entry = &value["ReplayAssertRelationByIds"];
    assert!(entry.get("assertion").is_none());
    let cites = workspace::iri(ids::REL_CITES);
    assert_eq!(
        entry["relation"],
        serde_json::json!({
            "predicate_uuid": mere::model::relation::stored::predicate_uuid(cites),
            "label": "historical reason",
        })
    );
    let frame = serde_json::to_value(&legacy[5]).unwrap();
    assert_eq!(
        frame["ReplayAssertRelationByIds"]["relation"]["predicate"],
        workspace::iri(ws::REL_ARRANGEMENT_FRAME_MEMBER),
        "a workspace term is not a core one"
    );
    for delta in &legacy {
        let again: CapturedDelta =
            serde_json::from_value(serde_json::to_value(delta).unwrap()).unwrap();
        assert_eq!(&again, delta);
    }
}

/// Writes the positional fixture from the JSON one; run once when the
/// record shape moves.
#[test]
#[ignore = "writes the fixture"]
fn write_captured_postcard_fixture() {
    let json: Vec<CapturedDelta> = serde_json::from_slice(LEGACY_JSON).unwrap();
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/graph/capture/fixtures/captured-with-decay.postcard"
    );
    std::fs::write(path, postcard::to_allocvec(&json).unwrap()).unwrap();
}
