use super::*;

mod personal;
use kernel::graph::apply::{GraphDelta, add_node, apply_graph_delta};

fn fixture() -> (Graph, FormeSession, [Uuid; 3]) {
    let mut graph = Graph::new();
    let members = [Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3)];
    for member in members {
        add_node(
            &mut graph,
            Some(member),
            "https://example.org/".into(),
            Default::default(),
        );
    }
    let mut workspace = FormeWorkspace::<NoPreferences>::new(Uuid::from_u128(10));
    workspace.open(members[0], &graph).unwrap();
    (graph, FormeSession::new(workspace), members)
}
fn persisted(session: &FormeSession) -> Vec<u8> {
    serde_json::to_vec(&session.saved).unwrap()
}
fn commit(session: &mut FormeSession, kind: SaveKind, now_ms: u64) -> Vec<u8> {
    let proposal = session.prepare_save(kind, now_ms).unwrap();
    let bytes = proposal.bytes().unwrap();
    session.finish_save(proposal, Ok(())).unwrap();
    bytes
}

#[test]
fn draft_discard_and_acknowledged_apply_preserve_history_boundaries() {
    let (graph, mut session, [a, b, _]) = fixture();
    session.unlock().unwrap();
    session.edit(None, 1, |w| w.open(b, &graph)).unwrap();
    assert_eq!(session.view().members(), vec![a, b]);
    assert!(session.draft_undo(false).unwrap());
    assert_eq!(session.view().members(), vec![a]);
    session.discard().unwrap();
    assert_eq!(session.committed().members(), vec![a]);

    session.unlock().unwrap();
    session.edit(None, 2, |w| w.open(b, &graph)).unwrap();
    let proposal = session.prepare_save(SaveKind::Apply, 3).unwrap();
    assert!(!proposal.bytes().unwrap().is_empty());
    session.finish_save(proposal, Ok(())).unwrap();
    assert_eq!(session.committed().members(), vec![a, b]);
}

#[test]
fn failed_write_retains_draft_and_stale_ack_cannot_commit() {
    let (graph, mut session, [a, b, _]) = fixture();
    session.unlock().unwrap();
    session.edit(None, 1, |w| w.open(b, &graph)).unwrap();
    let proposal = session.prepare_save(SaveKind::Apply, 2).unwrap();
    let bytes = proposal.bytes().unwrap();
    assert!(
        session
            .finish_save(proposal.clone(), Err("offline".into()))
            .is_err()
    );
    assert!(session.editing());
    assert_eq!(session.committed().members(), vec![a]);
    assert!(session.finish_save(proposal, Ok(())).is_err());
    let restored =
        FormeSession::<NoPreferences>::from_bytes(Some(&bytes), Uuid::from_u128(10), &graph)
            .unwrap();
    assert_eq!(restored.committed().members(), vec![a, b]);
}

#[test]
fn load_gate_rejects_superseded_requests_and_mismatched_owners() {
    let mut gate = FormeLoadGate::default();
    let old = gate.request(Uuid::from_u128(1));
    let active = gate.request(Uuid::from_u128(2));
    assert!(!gate.accepts(old, Some(old.owner)));
    assert!(!gate.accepts(active, Some(old.owner)));
    assert!(gate.accepts(active, Some(active.owner)));
    assert!(gate.finish_error(active, Some(active.owner)));
    assert_eq!(gate.active(), None);
}

#[test]
fn current_record_requires_an_explicit_history_version() {
    let (graph, session, _) = fixture();
    let legacy_flat_workspace = serde_json::to_vec(session.view()).unwrap();
    assert!(
        FormeSession::<NoPreferences>::from_bytes(
            Some(&legacy_flat_workspace),
            Uuid::from_u128(10),
            &graph
        )
        .is_err()
    );
    assert_eq!(session.committed().document.graph_id, Uuid::from_u128(10));
}

fn member_identities(workspace: &FormeWorkspace) -> Vec<(Uuid, Uuid)> {
    use incipit::forme::ArrangementNodeKind;
    workspace
        .document
        .arrangement
        .nodes()
        .filter_map(|node| match node.kind {
            ArrangementNodeKind::MemberIntent { member } => Some((member, node.id.as_uuid())),
            _ => None,
        })
        .collect()
}

#[test]
fn preview_is_non_mutating_and_geometry_edits_retain_forme_member_identity() {
    let (graph, mut session, [a, b, c]) = fixture();
    let id = session.committed().document.id;
    let root = session.committed().document.arrangement.root();
    let identities = member_identities(session.committed());
    session.unlock().unwrap();
    session
        .edit(None, 0, |workspace| workspace.open(b, &graph))
        .unwrap();
    let undo_before_preview = session.can_undo();
    let region = session.view().region();
    let cell = &region.cells[0];
    let [x, y, r, bottom] = region.cell_world_bounds(cell);
    let candidate = session
        .drop_preview(c, (x + 1., (y + bottom) / 2.), &graph)
        .unwrap()
        .unwrap();
    assert_eq!(
        session.view().members().len(),
        2,
        "preview does not commit membership"
    );
    assert_eq!(
        session.can_undo(),
        undo_before_preview,
        "preview does not change draft history"
    );
    assert!(session.draft_undo(false).unwrap());
    assert_eq!(session.view().members(), vec![a]);
    assert!(!session.can_undo(), "preview adds no second undo entry");
    assert!(session.draft_undo(true).unwrap());
    assert_eq!(session.view().members(), vec![a, b]);
    assert_eq!(candidate.document.id, id);
    assert_eq!(candidate.document.arrangement.root(), root);
    for identity in &identities {
        assert!(member_identities(&candidate).contains(identity));
    }
    session
        .edit(None, 1, |workspace| {
            *workspace = candidate;
            Ok(())
        })
        .unwrap();
    assert_eq!(session.view().document.arrangement.root(), root);
    for identity in identities {
        assert!(member_identities(session.view()).contains(&identity));
    }
    assert!(r > x);
}

#[test]
fn draft_history_coalesces_dividers_and_scopes_nested_membership_undo() {
    let (graph, mut session, [a, b, c]) = fixture();
    let original = LayoutState::capture(session.committed());
    session.unlock().unwrap();
    session
        .edit(None, 0, |w| {
            w.open(b, &graph)?;
            w.open(c, &graph)
        })
        .unwrap();
    let added = LayoutState::capture(session.view());
    session
        .edit(None, 1, |w| {
            let mut layout = w.layout();
            layout.move_to_slot_of(c, b);
            layout.split_beside_axis(b, a, workbench::SplitAxis::Column, true);
            w.keep_layout(&layout);
            Ok(())
        })
        .unwrap();
    let nested = LayoutState::capture(session.view());
    for (time, fraction) in [(100, 0.4), (200, 0.3), (300, 0.2)] {
        session
            .edit(Some("divider:root".into()), time, |w| {
                let mut layout = w.layout();
                assert!(layout.set_split_fractions(&[], &[fraction, 1. - fraction]));
                w.keep_layout(&layout);
                Ok(())
            })
            .unwrap();
    }
    let sized = LayoutState::capture(session.view());
    session.draft_undo(false).unwrap();
    assert_eq!(LayoutState::capture(session.view()), nested);
    session.draft_undo(false).unwrap();
    assert_eq!(LayoutState::capture(session.view()), added);
    session.draft_undo(false).unwrap();
    assert_eq!(LayoutState::capture(session.view()), original);
    assert!(!session.can_undo());
    for _ in 0..3 {
        assert!(session.draft_undo(true).unwrap());
    }
    assert_eq!(LayoutState::capture(session.view()), sized);
}

#[test]
fn discard_keeps_graph_and_other_workspace_unchanged_and_resets_draft_history() {
    let (graph, mut session, [_, _, c]) = fixture();
    let (_, other, _) = fixture();
    let other_before = serde_json::to_vec(other.committed()).unwrap();
    let original = LayoutState::capture(session.committed());
    session.unlock().unwrap();
    session
        .edit(None, 0, |w| {
            w.open(c, &graph)?;
            w.bounds[0] -= 50.;
            Ok(())
        })
        .unwrap();
    session.discard().unwrap();
    assert!(session.view().locked);
    assert_eq!(LayoutState::capture(session.view()), original);
    assert!(graph.get_node_by_id(c).is_some());
    assert_eq!(serde_json::to_vec(other.committed()).unwrap(), other_before);
    session.unlock().unwrap();
    assert!(!session.can_undo());
    assert!(!session.can_redo());
}

#[test]
fn saved_redo_visibility_and_source_are_reconciled_across_reopen() {
    let (mut graph, mut session, [_, _, c]) = fixture();
    let graph_id = session.committed().document.graph_id;
    session.unlock().unwrap();
    session
        .edit(None, 0, |w| {
            w.open(Uuid::from_u128(2), &graph)?;
            w.open(c, &graph)
        })
        .unwrap();
    let applied = commit(&mut session, SaveKind::Apply, 10);
    let tile_id = session.committed().tile_for_member(c);
    session.unlock().unwrap();
    session
        .edit(None, 1, |w| {
            w.bounds[0] -= 50.;
            Ok(())
        })
        .unwrap();
    let visible = commit(&mut session, SaveKind::Visibility, 11);
    assert!(session.editing() && session.dirty());
    session.discard().unwrap();
    assert!(!session.view().visible);
    let key = graph.get_node_key_by_id(c).unwrap();
    apply_graph_delta(
        &mut graph,
        GraphDelta::SetNodeTitle {
            key,
            title: "source edit after layout save".into(),
        },
    );
    let mut reopened =
        FormeSession::<NoPreferences>::from_bytes(Some(&visible), graph_id, &graph).unwrap();
    commit(&mut reopened, SaveKind::Undo, 12);
    assert_eq!(reopened.view().members().len(), 1);
    assert!(!reopened.view().visible);
    let mut reopened =
        FormeSession::<NoPreferences>::from_bytes(Some(&persisted(&reopened)), graph_id, &graph)
            .unwrap();
    commit(&mut reopened, SaveKind::Redo, 13);
    assert_eq!(reopened.view().members().len(), 3);
    assert_eq!(reopened.view().tile_for_member(c), tile_id);
    assert_eq!(
        graph.get_node(key).unwrap().title,
        "source edit after layout save"
    );
    assert!(FormeSession::<NoPreferences>::from_bytes(Some(&applied), graph_id, &graph).is_ok());
}

#[test]
fn removed_graph_members_are_not_resurrected_by_saved_undo_history() {
    let (mut graph, mut session, [_, _, c]) = fixture();
    let graph_id = session.committed().document.graph_id;
    session.unlock().unwrap();
    session
        .edit(None, 0, |w| {
            w.open(Uuid::from_u128(2), &graph)?;
            w.open(c, &graph)
        })
        .unwrap();
    commit(&mut session, SaveKind::Apply, 1);
    session.unlock().unwrap();
    session
        .edit(None, 2, |w| {
            w.bounds[0] -= 50.;
            Ok(())
        })
        .unwrap();
    let bytes = commit(&mut session, SaveKind::Apply, 3);
    let key = graph.get_node_key_by_id(c).unwrap();
    apply_graph_delta(&mut graph, GraphDelta::RemoveNode { key });
    let mut reopened =
        FormeSession::<NoPreferences>::from_bytes(Some(&bytes), graph_id, &graph).unwrap();
    commit(&mut reopened, SaveKind::Undo, 4);
    assert!(!reopened.view().members().contains(&c));
    assert!(
        !reopened
            .view()
            .region()
            .cells
            .iter()
            .any(|cell| cell.member == c)
    );
}

#[test]
fn center_edge_and_outside_drop_proposals_keep_draft_state_until_accepted() {
    let (graph, mut session, [_, b, c]) = fixture();
    session.unlock().unwrap();
    session.edit(None, 0, |w| w.open(b, &graph)).unwrap();
    let region = session.view().region();
    let [x, y, r, bottom] = region.cell_world_bounds(&region.cells[0]);
    let center = session
        .drop_proposal(c, ((x + r) / 2., (y + bottom) / 2.), &graph)
        .unwrap()
        .unwrap();
    assert_eq!(center.effect, DropEffect::Stack);
    assert_eq!(center.workspace.members().len(), 3);
    let edge = session
        .drop_proposal(c, ((x + r) / 2., y + 1.), &graph)
        .unwrap()
        .unwrap();
    assert_eq!(edge.effect, DropEffect::Split(workbench::Edge::Top));
    assert_eq!(
        edge.effect.preview_bounds(edge.bounds),
        [x, y, r, (y + bottom) / 2.]
    );
    assert!(
        session
            .drop_preview(c, (region.bounds[2] + 10., y), &graph)
            .unwrap()
            .is_none()
    );
    assert_eq!(session.view().members().len(), 2);
    assert!(session.dirty());
}

#[test]
fn collapsed_world_geometry_is_rejected_without_changing_draft_or_saved_bytes() {
    let (graph, mut session, [a, b, _]) = fixture();
    session.unlock().unwrap();
    session
        .edit(None, 0, |w| {
            w.open(b, &graph)?;
            let mut layout = w.layout();
            layout.split_beside_axis(a, b, workbench::SplitAxis::Row, true);
            w.keep_layout(&layout);
            Ok(())
        })
        .unwrap();
    let original = LayoutState::capture(session.view());
    let invalid = session.edit(None, 1, |w| {
        let Some(TreeGeometry::Split { children, .. }) = &mut w.geometry else {
            panic!("split expected")
        };
        children[0].fraction = f32::MIN_POSITIVE;
        children[1].fraction = f32::MAX / 2.;
        Ok(())
    });
    assert!(invalid.is_err());
    assert_eq!(LayoutState::capture(session.view()), original);
    let before = persisted(&session);
    let valid_workspace = session.view().clone();
    let Some(TreeGeometry::Split { children, .. }) =
        &mut session.draft.as_mut().unwrap().workspace.geometry
    else {
        panic!("split expected")
    };
    children[0].fraction = f32::MIN_POSITIVE;
    children[1].fraction = f32::MAX / 2.;
    assert!(
        session
            .view()
            .validate(session.view().document.graph_id)
            .is_err()
    );
    let after = serde_json::to_vec(&session.saved).unwrap();
    assert_eq!(after, before);
    let mut record = SavedRecord::new(valid_workspace.clone());
    let mut collapsed = LayoutState::capture(&valid_workspace);
    let Some(TreeGeometry::Split { children, .. }) = &mut collapsed.geometry else {
        panic!("split expected")
    };
    children[0].fraction = f32::MIN_POSITIVE;
    children[1].fraction = f32::MAX / 2.;
    record.layout_undo.push(collapsed);
    let corrupt = serde_json::to_vec(&record).unwrap();
    assert!(
        FormeSession::<NoPreferences>::from_bytes(
            Some(&corrupt),
            session.committed().document.graph_id,
            &graph
        )
        .is_err()
    );
}

#[test]
fn failed_saved_undo_keeps_cursor_and_malformed_history_is_rejected() {
    let (graph, mut session, [_, b, _]) = fixture();
    session.unlock().unwrap();
    session.edit(None, 0, |w| w.open(b, &graph)).unwrap();
    commit(&mut session, SaveKind::Apply, 1);
    let current = LayoutState::capture(session.committed());
    let proposal = session.prepare_save(SaveKind::Undo, 2).unwrap();
    assert!(
        session
            .finish_save(proposal, Err("offline".into()))
            .is_err()
    );
    assert_eq!(LayoutState::capture(session.committed()), current);
    assert!(session.can_undo());
    assert!(!session.can_redo());
    let mut record: serde_json::Value = serde_json::from_slice(&persisted(&session)).unwrap();
    record["history_version"] = 99.into();
    let corrupt = serde_json::to_vec(&record).unwrap();
    assert!(
        FormeSession::<NoPreferences>::from_bytes(
            Some(&corrupt),
            session.committed().document.graph_id,
            &graph
        )
        .is_err()
    );
}

#[test]
fn baseline_is_the_loaded_bytes_then_the_bytes_an_acknowledged_save_wrote() {
    let (graph, mut session, [_, b, _]) = fixture();
    let owner = Uuid::from_u128(10);
    assert_eq!(
        session.baseline(),
        None,
        "a new session starts on an empty slot"
    );
    session.unlock().unwrap();
    session.edit(None, 1, |w| w.open(b, &graph)).unwrap();
    let first = session.prepare_save(SaveKind::Apply, 2).unwrap();
    assert_eq!(first.baseline(), None);
    let written = first.bytes().unwrap();
    session.finish_save(first, Ok(())).unwrap();
    assert_eq!(session.baseline(), Some(written.as_slice()));

    let mut reloaded =
        FormeSession::<NoPreferences>::from_bytes(Some(&written), owner, &graph).unwrap();
    assert_eq!(reloaded.baseline(), Some(written.as_slice()));
    let hide = reloaded.prepare_save(SaveKind::Visibility, 3).unwrap();
    assert_eq!(hide.baseline(), Some(written.as_slice()));
    let refused = hide.clone();
    reloaded
        .finish_save(hide, Err("changed elsewhere".into()))
        .unwrap_err();
    assert_eq!(
        reloaded.baseline(),
        Some(written.as_slice()),
        "a refused write keeps the baseline it was refused against"
    );
    assert!(reloaded.finish_save(refused, Ok(())).is_err());
    let hide = reloaded.prepare_save(SaveKind::Visibility, 4).unwrap();
    let hidden = hide.bytes().unwrap();
    reloaded.finish_save(hide, Ok(())).unwrap();
    assert_eq!(reloaded.baseline(), Some(hidden.as_slice()));
    assert_ne!(hidden, written);
}
