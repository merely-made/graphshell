// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Tests for the view sidecar, moved with it from pandect (engine split D78).

use super::*;
use mere::profile::core::{self, ids};

fn temp_session_dir(label: &str) -> PathBuf {
    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("mere-view-intent-test-{label}-{pid}-{nanos}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn fixture_frame() -> String {
    "11111111-2222-3333-4444-555555555555".to_string()
}

fn sample_intent() -> ViewIntent {
    let mut intent = ViewIntent::new();
    intent.hidden_relations.insert(HiddenRelationRecord::new(
        Uuid::from_u128(0xa1),
        Uuid::from_u128(0xa2),
        core::iri(ids::REL_CITES),
    ));
    intent.hidden_relations.insert(HiddenRelationRecord::new(
        Uuid::from_u128(0xb1),
        Uuid::from_u128(0xb2),
        core::iri(ids::REL_HYPERLINK),
    ));
    intent
}

#[test]
fn save_then_load_round_trips_intent() {
    let dir = temp_session_dir("round-trip");
    let frame = fixture_frame();
    let original = sample_intent();
    save_view_intent(&dir, &frame, 7, &original).unwrap();
    let restored = load_view_intent(&dir, &frame, 7)
        .unwrap()
        .expect("intent file should be present");
    assert_eq!(restored, original);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn attention_round_trips_and_stays_out_of_the_arrangement() {
    let attention = AttentionState {
        camera: Some(CameraSnapshot {
            coefficients: [2.0, 0.0, 0.0, 2.0, 5.0, -5.0],
        }),
        focus: Some("https://example.com/page".to_string()),
        mirror_tiles: true,
    };
    assert!(!attention.is_empty());
    let bytes = serde_json::to_vec(&attention).unwrap();
    assert_eq!(
        serde_json::from_slice::<AttentionState>(&bytes).unwrap(),
        attention
    );
    assert!(AttentionState::default().is_empty());
    let keys = serde_json::to_value(ViewIntent::new()).unwrap();
    for key in ["camera", "focus", "mirror_tiles"] {
        assert!(keys.get(key).is_none(), "{key} is not arrangement");
    }
}

#[test]
fn link_hide_round_trips_and_counts_as_nonempty() {
    let dir = temp_session_dir("link-hide-round-trip");
    let frame = fixture_frame();
    let mut intent = ViewIntent::new();
    let key = LinkKey::new(sceno::LinkStratum::Surface, "surface:two", "surface:one");
    intent.hidden_links.insert(key.clone());
    intent.hidden_links.insert(LinkKey::new(
        sceno::LinkStratum::Resource,
        "surface:one",
        "surface:two",
    ));
    assert!(!intent.is_empty(), "a link hide alone is worth persisting");
    save_view_intent(&dir, &frame, 1, &intent).unwrap();
    let restored = load_view_intent(&dir, &frame, 1).unwrap().unwrap();
    assert_eq!(restored.hidden_links.len(), 2);
    assert!(restored.hidden_links.contains(&key));
    assert!(restored.hidden_relations.is_empty());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn exact_assertion_hides_round_trip_independently_and_compose_with_other_hides() {
    let dir = temp_session_dir("assertion-hide-round-trip");
    let frame = fixture_frame();
    let mut intent = ViewIntent::new();
    intent.hidden_relations.insert(HiddenRelationRecord::new(
        Uuid::from_u128(1),
        Uuid::from_u128(2),
        core::iri(ids::REL_CITES),
    ));
    intent.hidden_links.insert(LinkKey::new(
        sceno::LinkStratum::Surface,
        "surface:a",
        "surface:b",
    ));
    intent.hidden_assertions.insert("urn:assertion:one".into());
    assert!(!intent.is_empty());
    save_view_intent(&dir, &frame, 1, &intent).unwrap();
    let restored = load_view_intent(&dir, &frame, 1).unwrap().unwrap();
    assert_eq!(restored, intent);
    assert_eq!(
        restored.hidden_assertions,
        BTreeSet::from(["urn:assertion:one".into()])
    );
    assert_eq!(restored.hidden_links.len(), 1);
    assert_eq!(restored.hidden_relations.len(), 1);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn legacy_view_without_link_hides_loads_empty_link_set() {
    let dir = temp_session_dir("legacy-without-link-hides");
    let frame = fixture_frame();
    let path = view_intent_path(&dir, &frame, 1);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        r#"{"hidden_relations":[{"from_id":"00000000-0000-0000-0000-000000000001","to_id":"00000000-0000-0000-0000-000000000002","relation_tag":3}]}"#,
    )
    .unwrap();
    let restored = load_view_intent(&dir, &frame, 1).unwrap().unwrap();
    assert!(restored.hidden_links.is_empty());
    assert!(restored.hidden_assertions.is_empty());
    assert_eq!(restored.hidden_relations.len(), 1);
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn folds_round_trip_as_durable_view_state() {
    let dir = temp_session_dir("folds");
    let frame = fixture_frame();
    let mut intent = ViewIntent::new();
    intent.folds.push(
        FoldRecord::selection(
            crate::curation::FoldId::new(Uuid::from_u128(1).to_string()),
            "session:alpha/graph:current",
            [Uuid::from_u128(7), Uuid::from_u128(3)].map(|id| id.to_string()),
        )
        .expect("two members form a fold"),
    );
    assert!(!intent.is_empty(), "a fold alone is worth persisting");
    save_view_intent(&dir, &frame, 1, &intent).unwrap();
    let restored = load_view_intent(&dir, &frame, 1).unwrap().unwrap();
    assert_eq!(restored.folds, intent.folds);
    fs::remove_dir_all(&dir).ok();
}

/// A sidecar saved with forme's version 1 fold loads with the fold
/// migrated (Ruling 164): the same id and members, a summary stand-in,
/// no rule and no label. The next save writes version 2.
#[test]
fn a_saved_version_one_fold_migrates_on_load() {
    let dir = temp_session_dir("fold-v1");
    let frame = fixture_frame();
    let path = view_intent_path(&dir, &frame, 3);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let (fold, a, b) = (
        Uuid::from_u128(0xf0),
        Uuid::from_u128(1),
        Uuid::from_u128(2),
    );
    fs::write(
        &path,
        format!(
            r#"{{"hidden_relations":[],"folds":[{{"version":1,"id":"{fold}","source_scope":"session:alpha","members":["{a}","{b}"],"boundary_policy":"BundleByRelationFamily"}}]}}"#
        ),
    )
    .unwrap();
    let restored = load_view_intent(&dir, &frame, 3).unwrap().unwrap();
    let migrated = &restored.folds[0];
    assert_eq!(migrated.version, crate::curation::FOLD_RECORD_VERSION);
    assert_eq!(migrated.id.as_str(), fold.to_string());
    assert_eq!(migrated.members, vec![a.to_string(), b.to_string()]);
    assert_eq!(
        migrated.stand_in,
        crate::curation::FoldStandIn::Summary { label: None }
    );
    assert_eq!((&migrated.rule, &migrated.label), (&None, &None));
    save_view_intent(&dir, &frame, 3, &restored).unwrap();
    let written = fs::read_to_string(&path).unwrap();
    assert!(written.contains(r#""version": 2"#), "{written}");
    assert_eq!(
        load_view_intent(&dir, &frame, 3).unwrap().unwrap(),
        restored
    );
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn strategy_round_trips_and_counts_as_nonempty() {
    let dir = temp_session_dir("strategy");
    let frame = fixture_frame();
    let mut intent = ViewIntent::new();
    intent.strategy = Some("phyllotaxis.default".to_string());
    assert!(
        !intent.is_empty(),
        "a layout strategy alone is worth persisting"
    );
    save_view_intent(&dir, &frame, 1, &intent).unwrap();
    let restored = load_view_intent(&dir, &frame, 1).unwrap().unwrap();
    assert_eq!(restored.strategy.as_deref(), Some("phyllotaxis.default"));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn a_v1_value_decodes_as_arrangement_with_attention_dropped() {
    let stored = serde_json::json!({
        "strategy": "spectral.default",
        "hidden_assertions": ["a"],
        "camera": {"coefficients": [1.0, 0.0, 0.0, 1.0, 3.0, 4.0]},
        "focus": "https://example.com/page",
        "mirror_tiles": true,
    });
    let intent: ViewIntent = serde_json::from_value(stored).unwrap();
    assert_eq!(intent.strategy.as_deref(), Some("spectral.default"));
    assert!(intent.hidden_assertions.contains("a"));
    let bytes = serde_json::to_vec(&intent).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    for key in ["camera", "focus", "mirror_tiles"] {
        assert!(!text.contains(key), "{key} must not be re-encoded");
    }
}

#[test]
fn load_returns_none_when_no_file() {
    let dir = temp_session_dir("no-file");
    let frame = fixture_frame();
    let result = load_view_intent(&dir, &frame, 42).unwrap();
    assert!(result.is_none());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn exists_reflects_save_state() {
    let dir = temp_session_dir("exists");
    let frame = fixture_frame();
    assert!(!view_intent_exists(&dir, &frame, 1));
    save_view_intent(&dir, &frame, 1, &sample_intent()).unwrap();
    assert!(view_intent_exists(&dir, &frame, 1));
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn save_overwrites_existing_intent_atomically() {
    let dir = temp_session_dir("overwrite");
    let frame = fixture_frame();
    save_view_intent(&dir, &frame, 1, &sample_intent()).unwrap();
    let mut updated = ViewIntent::new();
    updated.hidden_relations.insert(HiddenRelationRecord::new(
        Uuid::from_u128(0xc1),
        Uuid::from_u128(0xc2),
        core::iri(ids::REL_HYPERLINK),
    ));
    save_view_intent(&dir, &frame, 1, &updated).unwrap();
    let restored = load_view_intent(&dir, &frame, 1).unwrap().unwrap();
    assert_eq!(restored.hidden_relations.len(), 1);
    assert!(
        restored
            .hidden_relations
            .iter()
            .any(|r| r.from_id == Uuid::from_u128(0xc1))
    );
    // No leftover .tmp file from the atomic write.
    let tmp = view_intent_path(&dir, &frame, 1).with_extension("json.tmp");
    assert!(!tmp.exists());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn empty_intent_round_trips_identically() {
    let dir = temp_session_dir("empty");
    let frame = fixture_frame();
    let original = ViewIntent::new();
    save_view_intent(&dir, &frame, 9, &original).unwrap();
    let restored = load_view_intent(&dir, &frame, 9).unwrap().unwrap();
    assert!(restored.is_empty());
    assert_eq!(restored, ViewIntent::default());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn malformed_json_returns_invalid_data_error() {
    let dir = temp_session_dir("malformed");
    let frame = fixture_frame();
    let path = view_intent_path(&dir, &frame, 5);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "{ not json at all").unwrap();
    match load_view_intent(&dir, &frame, 5) {
        Err(e) => assert_eq!(e.kind(), io::ErrorKind::InvalidData),
        Ok(_) => panic!("expected malformed JSON to fail parsing"),
    }
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn save_creates_views_and_frame_subdirectories() {
    let dir = temp_session_dir("dir-create");
    let frame = fixture_frame();
    assert!(!dir.join(VIEW_INTENT_DIR).exists());
    save_view_intent(&dir, &frame, 1, &sample_intent()).unwrap();
    assert!(dir.join(VIEW_INTENT_DIR).join(&frame).exists());
    fs::remove_dir_all(&dir).ok();
}

#[test]
fn intent_path_composition_matches_spec() {
    let dir = PathBuf::from("/tmp/mere-test");
    let path = view_intent_path(&dir, "frame-abc", 42);
    let expected = dir.join("views").join("frame-abc").join("42.json");
    assert_eq!(path, expected);
}

#[test]
fn relation_iri_round_trips_through_disk() {
    let dir = temp_session_dir("iri-round-trip");
    let frame = fixture_frame();
    let mut original = ViewIntent::new();
    let (from, to) = (Uuid::from_u128(1), Uuid::from_u128(2));
    original.hidden_relations.insert(HiddenRelationRecord::new(
        from,
        to,
        core::iri(ids::REL_CITES),
    ));
    save_view_intent(&dir, &frame, 1, &original).unwrap();
    let restored = load_view_intent(&dir, &frame, 1).unwrap().unwrap();
    let record = restored.hidden_relations.iter().next().unwrap();
    assert_eq!(record.relation, core::iri(ids::REL_CITES));
    fs::remove_dir_all(&dir).ok();
}

/// D19: the ordinal tags written before L7 read once as the IRIs they named.
#[test]
fn an_old_relation_tag_reads_as_its_iri_and_saves_as_the_iri() {
    use kernel::workspace::{self, ids as ws};
    let cases = [
        (3, core::iri(ids::REL_CITES)),
        (0, core::iri(ids::REL_HYPERLINK)),
        (0x00ff_ffff, core::iri(ids::FAMILY_SEMANTIC)),
        (1 << 24, workspace::iri(ws::FAMILY_TRAVERSAL)),
        (2 << 24 | 2, core::iri(ids::REL_CONTAINMENT_FILESYSTEM)),
        (3 << 24, workspace::iri(ws::REL_ARRANGEMENT_FRAME_MEMBER)),
        (4 << 24 | 4, core::iri(ids::REL_IMPORTED_FILESYSTEM_IMPORT)),
        (5 << 24 | 9, core::iri(ids::REL_PROVENANCE_MERGED_FROM)),
    ];
    for (tag, iri) in cases {
        let json = format!(
            r#"{{"from_id":"00000000-0000-0000-0000-000000000001","to_id":"00000000-0000-0000-0000-000000000002","relation_tag":{tag}}}"#
        );
        let record: HiddenRelationRecord = serde_json::from_str(&json).unwrap();
        assert_eq!(record.relation, iri, "tag {tag:#x}");
        let saved = serde_json::to_value(&record).unwrap();
        // Saved by UUID, and by IRI only off the core pack (D28).
        let uuid = mere::model::relation::stored::predicate_uuid(iri);
        let off_core = mere::model::relation::stored::stored_iri(iri);
        assert_eq!(saved["relation"]["uuid"], serde_json::json!(uuid));
        assert_eq!(
            saved["relation"].get("iri").and_then(|v| v.as_str()),
            off_core
        );
        assert!(saved.get("relation_tag").is_none());
        let again: HiddenRelationRecord = serde_json::from_value(saved).unwrap();
        assert_eq!(again, record);
    }
    // A traversal family is a workspace term, so it keeps its IRI.
    assert!(
        mere::model::relation::stored::stored_iri(workspace::iri(ws::FAMILY_TRAVERSAL)).is_some()
    );
    // Unlike the numeric tags above, a pre-L7 text-only predicate is an
    // explicitly refused form (long-runs D82). Its UUID + IRI twin still reads.
    use mere::model::old_form;
    let iri_text = r#"{"from_id":"00000000-0000-0000-0000-000000000001","to_id":"00000000-0000-0000-0000-000000000002","relation":"urn:test:open"}"#;
    let error = serde_json::from_str::<HiddenRelationRecord>(iri_text).unwrap_err();
    assert_eq!(
        old_form::form_in(&error.to_string()),
        Some(old_form::PREDICATE_TEXT)
    );
    let open = HiddenRelationRecord::new(Uuid::from_u128(1), Uuid::from_u128(2), "urn:test:open");
    let mut saved = serde_json::to_value(&open).unwrap();
    assert_eq!(
        serde_json::from_value::<HiddenRelationRecord>(saved.clone()).unwrap(),
        open
    );
    saved["relation"].as_object_mut().unwrap().remove("iri");
    assert!(serde_json::from_value::<HiddenRelationRecord>(saved).is_err());
    let unknown: HiddenRelationRecord = serde_json::from_str(
        r#"{"from_id":"00000000-0000-0000-0000-000000000001","to_id":"00000000-0000-0000-0000-000000000002","relation_tag":4278190080}"#,
    )
    .unwrap();
    assert_eq!(unknown.relation, "urn:mere:relation-tag:0xff000000");
}
