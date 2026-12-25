use super::*;

#[test]
fn personal_edits_require_acknowledgement_but_never_enter_named_history() {
    let (graph, mut session, [a, b, _]) = fixture();
    let kind = session.personal_edit(|w| w.open(b, &graph)).unwrap();
    assert!(!session.editing());
    assert!(session.view().locked);
    assert_eq!(session.view().members(), vec![a, b]);
    assert_eq!(session.committed().members(), vec![a]);
    assert!(session.unlock().is_err());
    assert!(session.personal_edit(|_| Ok(())).is_err());
    let prefs = session.preferences_update(false, |_| {});
    assert!(session.prepare_save(prefs, 1).is_err());
    assert!(session.prepare_save(SaveKind::Visibility, 1).is_err());
    let save = session.prepare_save(kind.clone(), 2).unwrap();
    let stale = save.clone();
    assert!(session.discard().is_err());
    assert!(
        session
            .finish_save(save, Err("store unavailable".into()))
            .is_err()
    );
    assert_eq!(session.committed().members(), vec![a]);
    assert_eq!(session.pending_personal(), Some(kind.clone()));
    let retry = session.prepare_save(kind.clone(), 3).unwrap();
    assert!(session.finish_save(stale, Ok(())).is_err());
    assert!(session.busy());
    let bytes = retry.bytes().unwrap();
    session.finish_save(retry, Ok(())).unwrap();
    assert_eq!(session.baseline(), Some(bytes.as_slice()));
    assert!(session.pending_personal().is_none());
    assert!(session.prepare_save(kind, 4).is_err());
    assert_eq!(session.committed().members(), vec![a, b]);
    assert!(!session.can_undo());
    let restored = FormeSession::<NoPreferences>::from_bytes(
        Some(&bytes),
        session.view().document.graph_id,
        &graph,
    )
    .unwrap();
    assert_eq!(restored.view().members(), vec![a, b]);
    assert!(!restored.can_undo());
}

#[test]
fn draft_and_personal_changes_cannot_replace_each_other_or_reuse_discarded_ids() {
    let (graph, mut session, [a, b, c]) = fixture();
    let previous = persisted(&session);
    session.unlock().unwrap();
    session.edit(None, 1, |w| w.open(b, &graph)).unwrap();
    let draft_tile = session.view().tile_for_member(b).unwrap();
    assert!(session.personal_edit(|w| w.open(c, &graph)).is_err());
    assert_eq!(session.view().members(), vec![a, b]);
    session.discard().unwrap();
    let kind = session.personal_edit(|w| w.open(c, &graph)).unwrap();
    let personal_tile = session.view().tile_for_member(c).unwrap();
    assert!(personal_tile.0 > draft_tile.0);
    session.discard().unwrap();
    assert_eq!(persisted(&session), previous);
    let fresh = session.personal_edit(|w| w.open(b, &graph)).unwrap();
    assert!(session.prepare_save(kind, 2).is_err());
    commit(&mut session, fresh, 3);
    assert!(session.committed().tile_for_member(b).unwrap().0 > personal_tile.0);
}

#[test]
fn limits_are_host_owned_and_checked_across_saved_layout_history() {
    let (graph, mut session, [a, b, _]) = fixture();
    let owner = session.view().document.graph_id;
    session.unlock().unwrap();
    session.edit(None, 1, |w| w.open(b, &graph)).unwrap();
    commit(&mut session, SaveKind::Apply, 2);
    let bytes = commit(&mut session, SaveKind::Undo, 3);
    assert_eq!(session.view().members(), vec![a]);
    let smaller = FormeLimits {
        members: 1,
        ..FormeLimits::default()
    };
    let load = |limits| {
        FormeSession::<NoPreferences>::from_bytes_with_limits(Some(&bytes), owner, &graph, limits)
    };
    assert!(load(smaller).is_err());
    assert!(
        load(FormeLimits {
            depth: 0,
            ..FormeLimits::default()
        })
        .is_err()
    );
    let mut ready = load(FormeLimits::default()).unwrap();
    assert!(ready.can_redo());
    assert!(ready.personal_edit(|w| w.set_limits(smaller)).is_err());
    assert!(ready.pending_personal().is_none());
    commit(&mut ready, SaveKind::Redo, 4);
    assert_eq!(ready.view().members(), vec![a, b]);
}

#[test]
fn personal_resize_uses_a_temporary_unlock_and_failures_leave_the_layout_unchanged() {
    let (graph, mut session, [_, b, _]) = fixture();
    let kind = session.personal_edit(|w| w.open(b, &graph)).unwrap();
    commit(&mut session, kind, 1);
    let resize = |fractions| workbench::TileEvent::DividerMoved {
        split: workbench::TilePath(vec![]),
        fractions,
    };
    let previous = persisted(&session);
    assert!(
        session
            .personal_edit(|w| w.event(resize(vec![0., 1.]), &graph))
            .is_err()
    );
    assert_eq!(persisted(&session), previous);
    let kind = session
        .personal_edit(|w| w.event(resize(vec![0.25, 0.75]), &graph))
        .unwrap();
    commit(&mut session, kind, 2);
    assert_eq!(session.view().layout().weights(), vec![0.25, 0.75]);
    assert!(session.view().locked);
    assert!(!session.can_undo());
}

#[test]
fn repeated_readings_survive_named_undo_and_are_pruned_together_by_source() {
    let (mut graph, mut session, [a, _, _]) = fixture();
    let owner = session.view().document.graph_id;
    let copy = Uuid::from_u128(42);
    session.unlock().unwrap();
    session
        .edit(None, 1, |w| w.duplicate_view_as(a, copy, &graph))
        .unwrap();
    let copy_tile = session.view().tile_for_member(copy).unwrap();
    commit(&mut session, SaveKind::Apply, 2);
    let bytes = commit(&mut session, SaveKind::Undo, 3);
    let reload =
        |graph: &Graph| FormeSession::<NoPreferences>::from_bytes(Some(&bytes), owner, graph);
    let mut restored = reload(&graph).unwrap();
    assert_eq!(restored.view().members(), vec![a]);
    commit(&mut restored, SaveKind::Redo, 4);
    assert_eq!(restored.view().members(), vec![a, copy]);
    assert_eq!(restored.view().document_for_view(copy), a);
    assert_eq!(restored.view().tile_for_member(copy), Some(copy_tile));
    let key = graph.get_node_key_by_id(a).unwrap();
    apply_graph_delta(&mut graph, GraphDelta::RemoveNode { key });
    let mut missing = reload(&graph).unwrap();
    commit(&mut missing, SaveKind::Redo, 5);
    assert!(missing.view().members().is_empty());
    add_node(
        &mut graph,
        Some(copy),
        "https://example.org/collision".into(),
        Default::default(),
    );
    assert!(reload(&graph).is_err());
}

#[test]
fn deep_geometry_roundtrips_in_live_state_and_both_history_stacks() {
    for depth in [30, 32, FormeLimits::MAX_DEPTH] {
        let (mut graph, _, [a, _, _]) = fixture();
        let owner = Uuid::from_u128(10);
        let limits = FormeLimits {
            depth,
            ..FormeLimits::default()
        };
        let mut workspace = FormeWorkspace::<NoPreferences>::new(owner);
        workspace.bounds = [0., 0., 240., 150.];
        workspace.set_limits(limits).unwrap();
        let mut layout = crate::TileLayout::new();
        layout.open_tile(a);
        workspace.open(a, &graph).unwrap();
        for n in 2..=depth as u128 + 1 {
            let view = Uuid::from_u128(n);
            if graph.get_node_by_id(view).is_none() {
                add_node(
                    &mut graph,
                    Some(view),
                    format!("https://example.org/{n}"),
                    Default::default(),
                );
            }
            workspace.open(view, &graph).unwrap();
            layout.open_in_slot_of(view, a);
            let axis = if n % 2 == 0 {
                workbench::SplitAxis::Column
            } else {
                workbench::SplitAxis::Row
            };
            layout.split_beside_axis(view, a, axis, true);
        }
        let mut session = FormeSession::new(workspace);
        session.unlock().unwrap();
        session
            .edit(None, 0, |w| {
                w.keep_layout(&layout);
                Ok(())
            })
            .unwrap();
        let reload = |bytes: &[u8]| {
            FormeSession::<NoPreferences>::from_bytes_with_limits(
                Some(bytes),
                owner,
                &graph,
                limits,
            )
            .unwrap()
        };
        let bytes = commit(&mut session, SaveKind::Apply, 1);
        let mut applied = reload(&bytes);
        assert_eq!(applied.view().geometry, layout.geometry());
        let undone = commit(&mut applied, SaveKind::Undo, 2);
        let mut undo = reload(&undone);
        let redone = commit(&mut undo, SaveKind::Redo, 3);
        let mut redo = reload(&redone);
        assert_eq!(redo.view().geometry, layout.geometry());
        redo.unlock().unwrap();
        redo.edit(None, 4, |w| {
            w.bounds[2] += 10.;
            Ok(())
        })
        .unwrap();
        let bytes = commit(&mut redo, SaveKind::Apply, 5);
        assert!(reload(&bytes).can_undo());
    }
}

#[test]
fn cold_reopen_preserves_personal_duplicates_and_saved_history_byte_for_byte() {
    let (graph, mut session, [a, b, _]) = fixture();
    let owner = session.view().document.graph_id;
    let copy = Uuid::from_u128(111);
    let save = session
        .personal_edit(|w| w.duplicate_view_as(a, copy, &graph))
        .unwrap();
    let refusal = session.prepare_save(save, 1).unwrap();
    assert!(session.finish_save(refusal, Err("offline".into())).is_err());
    let retry = session.pending_personal().unwrap();
    let reopen = |bytes: Vec<u8>| {
        let loaded =
            FormeSession::<NoPreferences>::from_bytes(Some(&bytes), owner, &graph).unwrap();
        assert_eq!(persisted(&loaded), bytes);
        loaded
    };
    let mut loaded = reopen(commit(&mut session, retry, 2));
    let copy_tile = loaded.view().tile_for_member(copy).unwrap();
    loaded.unlock().unwrap();
    loaded.edit(None, 3, |w| w.open(b, &graph)).unwrap();
    let mut applied = reopen(commit(&mut loaded, SaveKind::Apply, 4));
    let mut undone = reopen(commit(&mut applied, SaveKind::Undo, 5));
    assert_eq!(undone.view().members(), vec![a, copy]);
    let redone = reopen(commit(&mut undone, SaveKind::Redo, 6));
    assert_eq!(redone.view().tile_for_member(copy), Some(copy_tile));
    assert_eq!(redone.view().members(), vec![a, b, copy]);
}

#[test]
fn missing_source_prunes_its_duplicate_without_dropping_a_surviving_copy() {
    let (mut graph, mut session, [a, b, _]) = fixture();
    let owner = session.view().document.graph_id;
    let copy_a = Uuid::from_u128(111);
    let copy_b = Uuid::from_u128(112);
    let save = session
        .personal_edit(|w| {
            w.duplicate_view_as(a, copy_a, &graph)?;
            w.open(b, &graph)?;
            w.duplicate_view_as(b, copy_b, &graph)
        })
        .unwrap();
    commit(&mut session, save, 1);
    let tile = session.view().tile_for_member(copy_a).unwrap();
    let original = session.view().tile_for_member(a).unwrap();
    session.unlock().unwrap();
    session
        .edit(None, 2, |w| {
            w.event(workbench::TileEvent::Closed(original), &graph)
        })
        .unwrap();
    let bytes = commit(&mut session, SaveKind::Apply, 3);
    let key = graph.get_node_key_by_id(b).unwrap();
    apply_graph_delta(&mut graph, GraphDelta::RemoveNode { key });
    let mut restored =
        FormeSession::<NoPreferences>::from_bytes(Some(&bytes), owner, &graph).unwrap();
    assert_eq!(restored.view().members(), vec![copy_a]);
    assert_eq!(restored.view().document_for_view(copy_a), a);
    assert_eq!(restored.view().tile_for_member(copy_a), Some(tile));
    assert_eq!(restored.view().tile_tree(&graph).unwrap().tiles().len(), 1);
    commit(&mut restored, SaveKind::Undo, 4);
    assert_eq!(restored.view().members(), vec![a, copy_a]);
    let written = commit(&mut restored, SaveKind::Redo, 5);
    assert_eq!(restored.view().members(), vec![copy_a]);
    let again = FormeSession::<NoPreferences>::from_bytes(Some(&written), owner, &graph).unwrap();
    assert_eq!(persisted(&again), written);
}
