use super::*;
use std::collections::HashSet;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

#[test]
fn configured_limits_are_checked_before_replacing_live_or_saved_layouts() {
    let limits = FormeLimits {
        members: 2,
        remembered_ids: 2,
        depth: 0,
    };
    let mut layout = TileLayout::new();
    layout
        .try_edit(limits, |next| next.open_stack(&[id(1), id(2)]))
        .unwrap();
    let geometry = layout.geometry();
    assert!(
        layout
            .try_edit(limits, TileLayout::split_all)
            .unwrap_err()
            .contains("depth")
    );
    assert_eq!(layout.geometry(), geometry);
    let bytes = layout.to_persisted_json().unwrap();
    assert!(!bytes.contains("view_documents"));
    assert!(!bytes.contains("remembered_members"));
    let present = HashSet::from([id(1), id(2)]);
    let smaller = FormeLimits {
        members: 1,
        ..limits
    };
    assert!(TileLayout::from_persisted_json_with_limits(&bytes, &present, smaller).is_err());
    let mut restored = TileLayout::from_persisted_json(&bytes, &present).unwrap();
    assert_eq!(restored.geometry(), geometry);
    restored.close_tile(id(2));
    let bytes = restored.to_persisted_json().unwrap();
    let mut closed = TileLayout::from_persisted_json_with_limits(&bytes, &present, limits).unwrap();
    let reason = closed
        .try_edit(limits, |next| next.open_in_slot_of(id(3), id(1)))
        .unwrap_err();
    assert!(reason.contains("remembered"));
    assert_eq!(closed.open_members(), vec![id(1)]);
    assert!(!closed.duplicate_view_as(id(1), id(2)));
    assert!(
        closed
            .try_edit(limits, |next| next.open_in_slot_of(id(2), id(1)))
            .unwrap()
    );
    closed.clear_tiles();
    assert!(
        closed
            .try_edit(limits, |next| next.open_tile(id(3)))
            .is_err()
    );
}

#[test]
fn duplicated_tab_restores_by_document_even_when_the_original_is_closed() {
    let mut layout = TileLayout::new();
    let first = id(1);
    let second = id(2);
    layout.open_stack(&[first, second]);
    assert!(!layout.duplicate_view_as(first, second));
    let copy = layout.duplicate_view(first).unwrap();
    let stack = layout.slot_views().next().unwrap();
    assert_eq!(stack.members, &[first, copy, second]);
    assert_eq!(stack.members[stack.active], copy);
    assert_eq!(layout.document_for_view(copy), first);
    assert_eq!(
        layout.to_arrangement().0.referenced_members(),
        vec![first, second]
    );
    assert!(layout.close_tile(first));
    let bytes = layout.to_persisted_json().unwrap();
    let all = HashSet::from([first, second]);
    let mut restored = TileLayout::from_persisted_json(&bytes, &all).unwrap();
    assert_eq!(restored.view_for_document(first), Some(copy));
    assert!(restored.activate(second));
    assert!(!restored.open_tile(first));
    assert_eq!(restored.open_members(), vec![copy, second]);
    let slot = restored.slot_views().next().unwrap();
    assert_eq!(slot.members[slot.active], copy);
    assert!(restored.close_tile(copy));
    assert!(!restored.open_view_in_slot_of(copy, second, None));
    assert!(!restored.duplicate_view_as(second, copy));
    assert!(restored.open_view_in_slot_of(copy, first, Some(second)));
    assert_eq!(restored.document_for_view(copy), first);
    assert!(restored.canonical_roundtrips());
    let missing = TileLayout::from_persisted_json(&bytes, &HashSet::from([second])).unwrap();
    assert_eq!(missing.open_members(), vec![second]);
    assert!(TileLayout::from_persisted_json(&bytes, &HashSet::from([copy, second])).is_none());
}

#[test]
fn invalid_bindings_and_wholesale_replacement_are_refused() {
    let mut layout = TileLayout::new();
    layout.open_tile(id(1));
    assert!(layout.duplicate_view_as(id(1), id(2)));
    let valid = layout.to_persisted_json().unwrap();
    let mut record: serde_json::Value = serde_json::from_str(&valid).unwrap();
    let present = HashSet::from([id(1)]);
    for document in [id(2), id(3)] {
        record["view_documents"][id(2).to_string()] = serde_json::json!(document);
        assert!(TileLayout::from_persisted_json(&record.to_string(), &present).is_none());
    }
    assert!(
        layout
            .try_edit(FormeLimits::default(), |next| *next = TileLayout::new())
            .is_err()
    );
    assert_eq!(layout.document_for_view(id(2)), id(1));
    assert_eq!(layout.open_members(), vec![id(1), id(2)]);
    assert!(!layout.open_in_slot_of(id(1), id(3)));
    assert_eq!(layout.open_members(), vec![id(1), id(2)]);
}

#[test]
fn defaults_accept_256_occurrences_and_a_larger_host_can_restore_more() {
    let defaults = FormeLimits::default();
    assert_eq!(
        defaults,
        FormeLimits {
            members: 256,
            remembered_ids: 1024,
            depth: 32
        }
    );
    let mut layout = TileLayout::new();
    layout.open_stack(&(1..=256).map(id).collect::<Vec<_>>());
    layout.validate_limits(defaults).unwrap();
    let large = FormeLimits {
        members: 257,
        ..defaults
    };
    assert!(
        layout
            .try_edit(defaults, |next| next.duplicate_view(id(1)))
            .is_err()
    );
    assert_eq!(layout.tile_count(), 256);
    let copy = layout
        .try_edit(large, |next| next.duplicate_view(id(1)))
        .unwrap()
        .unwrap();
    let bytes = layout.to_persisted_json().unwrap();
    let present: HashSet<_> = (1..=256).map(id).collect();
    assert!(TileLayout::from_persisted_json(&bytes, &present).is_none());
    let restored = TileLayout::from_persisted_json_with_limits(&bytes, &present, large).unwrap();
    assert_eq!(restored.tile_count(), 257);
    assert_eq!(restored.document_for_view(copy), id(1));
}

fn deep_layout(depth: usize) -> TileLayout {
    let mut layout = TileLayout::new();
    layout.open_tile(id(1));
    for n in 2..=(depth as u128 + 1) {
        layout.open_in_slot_of(id(n), id(1));
        let axis = if n % 2 == 0 {
            workbench::SplitAxis::Column
        } else {
            workbench::SplitAxis::Row
        };
        layout.split_beside_axis(id(n), id(1), axis, true);
    }
    layout
}

#[test]
fn depth_limits_are_checked_before_and_after_reopen() {
    for depth in [32, FormeLimits::MAX_DEPTH] {
        let layout = deep_layout(depth);
        let limits = FormeLimits {
            depth,
            ..FormeLimits::default()
        };
        layout.validate_limits(limits).unwrap();
        let smaller = FormeLimits {
            depth: depth - 1,
            ..limits
        };
        assert!(layout.validate_limits(smaller).is_err());
        let present = layout.open_members().into_iter().collect();
        let bytes = layout.to_persisted_json().unwrap();
        let restored =
            TileLayout::from_persisted_json_with_limits(&bytes, &present, limits).unwrap();
        assert_eq!(restored.geometry(), layout.geometry());
        assert!(TileLayout::from_persisted_json_with_limits(&bytes, &present, smaller).is_err());
    }
    let unsupported = deep_layout(FormeLimits::MAX_DEPTH + 1);
    assert!(unsupported.to_persisted_json().is_err());
}
