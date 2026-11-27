// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Fold projection (a selection folded to one summary body) and source-time
//! scrubbing: a journal-prefix preview that must never rewrite live truth.

use super::*;

fn persisted_truth(mut snapshot: kernel::persistence::GraphSnapshot) -> Vec<u8> {
    // Snapshot creation stamps wall-clock seconds; compare every persisted fact.
    snapshot.timestamp_secs = 0;
    serde_json::to_vec(&snapshot).expect("graph persists")
}

#[test]
fn fold_selection_projects_a_summary_and_click_expands_without_mutating_graph() {
    let mut canvas = Canvas::new();
    let a = canvas.open_member_as_new_node(None, "https://fold-a.test");
    let b = canvas.open_member_as_new_node(None, "https://fold-b.test");
    let outside = canvas.open_member_as_new_node(None, "https://fold-outside.test");
    let ak = canvas.graph().get_node_by_id(a).unwrap().0;
    let bk = canvas.graph().get_node_by_id(b).unwrap().0;
    let outside_key = canvas.graph().get_node_by_id(outside).unwrap().0;
    assert!(canvas.assert_relation_between_members(
        a,
        b,
        mere::profile::core::iri(mere::profile::core::ids::REL_USER_GROUPED)
    ));
    assert!(canvas.assert_relation_between_members(
        a,
        outside,
        mere::profile::core::iri(mere::profile::core::ids::REL_CITES)
    ));
    assert!(canvas.assert_relation_between_members(
        b,
        outside,
        mere::profile::core::iri(mere::profile::core::ids::REL_QUOTES)
    ));
    canvas
        .view
        .set_position(ak, euclid::default::Point2D::new(0.0, 0.0));
    canvas
        .view
        .set_position(bk, euclid::default::Point2D::new(100.0, 0.0));
    canvas
        .view
        .set_position(outside_key, euclid::default::Point2D::new(200.0, 0.0));
    let folded_member_positions = [
        (ak, canvas.view.position_of(ak).expect("placed fold member")),
        (bk, canvas.view.position_of(bk).expect("placed fold member")),
    ];
    canvas.select_only(ak);
    assert!(canvas.toggle_select_member(b));
    let source_nodes = canvas.graph().nodes().count();
    let source_relations = canvas.graph().relations().count();
    let source_truth = persisted_truth(canvas.graph().to_snapshot());

    let fold_id = canvas
        .fold_selected("canvas:test")
        .expect("two selected nodes make a fold");
    let projection = canvas.fold_projections().pop().expect("the fold projects");
    let records = canvas.fold_records().to_vec();
    assert_eq!(
        records[0].rule,
        Some(incipit::curation::FoldRule::Selection)
    );
    assert_eq!(
        records[0].stand_in,
        incipit::curation::FoldStandIn::Summary { label: None }
    );
    assert_eq!(projection.members.len(), 2);
    assert_eq!(projection.stand_in, None, "a selection folds to a summary");
    assert_eq!(projection.badge(), "+2");
    assert_eq!(
        canvas.fold_summary_centers(),
        vec![PortablePoint::new(50.0, 0.0)],
        "the body sits at the members' centroid"
    );
    assert_eq!(canvas.fold_hidden_keys(), HashSet::from([ak, bk]));
    assert_eq!(projection.internal_relation_count, 1);
    assert_eq!(projection.boundary_bundles.len(), 1);
    assert_eq!(projection.boundary_bundles[0].count, 2);
    assert!(!canvas.node_in_scope(ak));
    assert!(!canvas.node_in_scope(bk));
    assert!(canvas.node_in_scope(outside_key));
    assert_eq!(canvas.graph().nodes().count(), source_nodes);
    assert_eq!(canvas.graph().relations().count(), source_relations);
    assert!(canvas.undo_fold(), "undo restores the pre-fold selection");
    assert!(canvas.fold_projections().is_empty());
    assert_eq!(canvas.selected, HashSet::from([ak, bk]));
    assert!(canvas.redo_fold(), "redo restores the same synthetic fold");
    assert_eq!(canvas.fold_projections()[0].fold_id, fold_id);

    let center = canvas
        .camera
        .to_screen(euclid::default::Point2D::new(50.0, 0.0));
    canvas.pointer_down(PointerButton::Left, center.0, center.1);
    assert!(canvas.pointer_up(PointerButton::Left, center.0, center.1));
    assert!(canvas.fold_projections().is_empty());
    assert_eq!(canvas.selected, HashSet::from([ak, bk]));
    assert!(canvas.restore_folds([]).is_empty());
    assert!(canvas.restore_folds(records).is_empty());
    assert_eq!(canvas.fold_projections().len(), 1);
    assert!(canvas.expand_selected_fold());
    assert_eq!(canvas.graph().nodes().count(), source_nodes);
    assert_eq!(canvas.graph().relations().count(), source_relations);
    assert_eq!(
        persisted_truth(canvas.graph().to_snapshot()),
        source_truth,
        "folding remains a byte-for-byte view action"
    );
    for (key, expected) in folded_member_positions {
        assert_eq!(
            canvas.view.position_of(key),
            Some(expected),
            "expanding restores the member's source-owned placement"
        );
    }
    assert!(
        !canvas.expand_fold(&fold_id),
        "the summary is already expanded"
    );
}

/// A canvas of five nodes: `root` contains `x` and `y`, `other` contains
/// `z`, laid out on a line.
fn two_hierarchies() -> (Canvas, [uuid::Uuid; 5]) {
    let mut graph = kernel::graph::Graph::new();
    let keys = [
        "https://root.fold.test",
        "https://x.fold.test",
        "https://y.fold.test",
        "https://other.fold.test",
        "https://z.fold.test",
    ]
    .map(|url| graph.add_node(url.into(), euclid::default::Point2D::zero()));
    let [root, x, y, other, z] = keys;
    for (from, to) in [(root, x), (root, y), (other, z)] {
        graph.assert_relation(
            from,
            to,
            kernel::graph::RelationClaim::of(mere::profile::core::ids::REL_CONTAINMENT_DOMAIN),
        );
    }
    let ids = keys.map(|key| graph.get_node(key).unwrap().id);
    let mut canvas = Canvas::with_graph(graph);
    for (index, key) in keys.into_iter().enumerate() {
        canvas.view.set_position(
            key,
            euclid::default::Point2D::new(index as f32 * 100.0, 0.0),
        );
    }
    (canvas, ids)
}

#[test]
fn several_folds_stand_in_as_members_with_badges_and_undo_as_a_set() {
    use crate::canvas::fold_projection::FoldTraversalDirection;

    let (mut canvas, [root, x, y, other, z]) = two_hierarchies();
    let key = |canvas: &Canvas, id| canvas.graph().get_node_key_by_id(id).unwrap();
    let first = canvas
        .collapse_descendants(
            key(&canvas, root),
            mere::profile::core::ids::FAMILY_CONTAINMENT,
            FoldTraversalDirection::Outgoing,
            "canvas:test",
        )
        .expect("root and its two children");
    let second = canvas
        .collapse_descendants(
            key(&canvas, other),
            mere::profile::core::ids::FAMILY_CONTAINMENT,
            FoldTraversalDirection::Outgoing,
            "canvas:test",
        )
        .expect("a second, disjoint fold");
    assert_ne!(first, second);
    assert_eq!(canvas.fold_records().len(), 2);
    assert_eq!(
        canvas.fold_records()[0].rule,
        Some(incipit::curation::FoldRule::Descendants {
            root: root.to_string(),
            family: "containment".into(),
            direction: incipit::curation::FoldDirection::Outgoing,
        })
    );
    assert!(
        canvas.node_in_scope(key(&canvas, root)),
        "the root stands in"
    );
    assert!(canvas.node_in_scope(key(&canvas, other)));
    for hidden in [x, y, z] {
        assert!(!canvas.node_in_scope(key(&canvas, hidden)));
    }
    assert_eq!(canvas.fold_of_member(z), Some(second.clone()));

    // A fold that would share a member with an active one is refused.
    canvas.select_only(key(&canvas, root));
    assert!(canvas.toggle_select_member(other));
    assert!(canvas.fold_selected("canvas:test").is_none());

    // Each stand-in carries its "+N", at its top-right corner.
    let badges = canvas.fold_badges();
    assert_eq!(
        badges
            .iter()
            .map(|badge| (badge.stand_in, badge.text.as_str()))
            .collect::<Vec<_>>(),
        vec![(Some(root), "+2"), (Some(other), "+1")]
    );
    let (sx, sy) = canvas.screen_position_of(key(&canvas, root)).unwrap();
    assert!(
        badges[0].at.0 > sx && badges[0].at.1 < sy,
        "{:?}",
        badges[0].at
    );

    // The badge is a hit target that expands its fold; the stand-in's own
    // body stays an ordinary node.
    assert!(canvas.set_fold_label(&first, Some("Root's contents".into())));
    assert!(!canvas.set_fold_label(&first, Some("  ".into())), "blank");
    let at = badges[1].at;
    canvas.pointer_down(PointerButton::Left, at.0, at.1);
    assert!(canvas.pointer_up(PointerButton::Left, at.0, at.1));
    assert_eq!(canvas.fold_records().len(), 1);
    assert_eq!(canvas.fold_records()[0].id, first);
    assert!(canvas.node_in_scope(key(&canvas, z)));

    // Undo walks the set back: the expand, then the label.
    assert!(canvas.undo_fold());
    assert_eq!(canvas.fold_records().len(), 2);
    assert_eq!(
        canvas.fold_records()[0].label.as_deref(),
        Some("Root's contents")
    );
    assert!(canvas.undo_fold());
    assert_eq!(canvas.fold_records()[0].label, None);
    assert!(canvas.redo_fold());
    assert!(canvas.redo_fold());
    assert_eq!(canvas.fold_records().len(), 1);

    // The scene draws one badge element per stand-in, and keeps the one
    // made for an expanded fold for reuse, hidden.
    assert!(canvas.undo_fold());
    canvas.frame(800, 600);
    assert_eq!(
        canvas
            .fold_badge_nodes
            .iter()
            .map(|(_, _, text)| text.as_str())
            .collect::<Vec<_>>(),
        vec!["+2", "+1"]
    );
    assert!(canvas.redo_fold());
    canvas.frame(800, 600);
    assert_eq!(canvas.fold_badge_nodes.len(), 2);
}

#[test]
fn a_collapse_absorbs_a_fold_inside_it_and_restore_refuses_stale_or_overlapping_records() {
    use crate::canvas::fold_projection::FoldTraversalDirection;

    let (mut canvas, [root, x, y, ..]) = two_hierarchies();
    let key = |canvas: &Canvas, id| canvas.graph().get_node_key_by_id(id).unwrap();
    canvas.select_only(key(&canvas, x));
    assert!(canvas.toggle_select_member(y));
    let inner = canvas.fold_selected("canvas:test").expect("x and y");
    let outer = canvas
        .collapse_descendants(
            key(&canvas, root),
            mere::profile::core::ids::FAMILY_CONTAINMENT,
            FoldTraversalDirection::Outgoing,
            "canvas:test",
        )
        .expect("the inner fold lies wholly inside");
    assert_eq!(
        canvas
            .fold_records()
            .iter()
            .map(|record| record.id.clone())
            .collect::<Vec<_>>(),
        vec![outer.clone()],
        "folds do not nest"
    );
    assert!(canvas.undo_fold());
    assert_eq!(canvas.fold_records()[0].id, inner, "one undo step");
    assert!(canvas.redo_fold());

    let kept = canvas.fold_records()[0].clone();
    let mut overlapping = kept.clone();
    overlapping.id = incipit::curation::FoldId::new("overlap");
    let mut stale = kept.clone();
    stale.id = incipit::curation::FoldId::new("stale");
    stale.members[1] = uuid::Uuid::from_u128(7).to_string();
    stale.members.sort();
    stale.stand_in = incipit::curation::FoldStandIn::Summary { label: None };
    stale.rule = None;
    let refused = canvas.restore_folds([kept.clone(), overlapping, stale]);
    assert_eq!(
        refused
            .iter()
            .map(|record| record.id.as_str())
            .collect::<Vec<_>>(),
        vec!["overlap", "stale"]
    );
    assert_eq!(canvas.fold_records(), &[kept]);
}

#[test]
fn restore_refuses_duplicate_fold_identity_even_with_disjoint_members() {
    let (mut canvas, [root, x, _, other, z]) = two_hierarchies();
    let id = incipit::curation::FoldId::new("same-fold");
    let first = incipit::curation::FoldRecord::selection(
        id.clone(),
        "canvas:test",
        [root, x].map(|id| id.to_string()),
    )
    .unwrap();
    let duplicate = incipit::curation::FoldRecord::selection(
        id,
        "canvas:test",
        [other, z].map(|id| id.to_string()),
    )
    .unwrap();
    assert_eq!(
        canvas.restore_folds([first.clone(), duplicate.clone()]),
        vec![duplicate]
    );
    assert_eq!(canvas.fold_records(), &[first]);
}

#[test]
fn source_time_canvas_keeps_live_graph_and_arrangement_while_previewing_a_journal_prefix() {
    use kernel::graph::{CapturedDelta, GraphJournal, Seq};

    let mut journal = GraphJournal::new();
    for (id, url) in [
        (1, "https://source-one.test/"),
        (2, "https://source-two.test/"),
        (3, "https://source-three.test/"),
    ] {
        journal.record(CapturedDelta::ReplayAddNodeWithIdIfMissing {
            id: uuid::Uuid::from_u128(id).to_string(),
            url: url.to_string(),
            position: [0.0, 0.0],
        });
    }

    let live = Canvas::with_graph(journal.replay());
    let mut source_canvas = SourceTimeCanvas::new(live);
    let live_one = uuid::Uuid::from_u128(1);
    let live_two = uuid::Uuid::from_u128(2);
    source_canvas
        .live_canvas_mut()
        .seed_cartography([(live_one, (100.0, 200.0)), (live_two, (300.0, 400.0))]);
    source_canvas
        .live_canvas_mut()
        .set_layout_strategy(Some("timeline.default".to_string()));
    let live_one_key = source_canvas
        .live_canvas()
        .graph()
        .get_node_key_by_id(live_one)
        .expect("first live member");
    let live_two_key = source_canvas
        .live_canvas()
        .graph()
        .get_node_key_by_id(live_two)
        .expect("second live member");
    source_canvas.live_canvas_mut().apply_strategy_positions(&[
        (live_one_key, PortablePoint::new(100.0, 200.0)),
        (live_two_key, PortablePoint::new(300.0, 400.0)),
    ]);
    source_canvas
        .live_canvas_mut()
        .set_selected_members(&[live_one]);
    let live_truth = persisted_truth(source_canvas.live_canvas().graph().to_snapshot());

    assert!(source_canvas.select(&journal, Seq(2)));
    assert_eq!(
        source_canvas.selection(),
        SourceTimeSelection::Historical(Seq(2))
    );
    assert_eq!(source_canvas.canvas().graph().node_count(), 2);
    assert_eq!(
        source_canvas.canvas().layout_strategy(),
        Some("timeline.default"),
        "a source change preserves the chosen arrangement"
    );
    let historical_one = source_canvas
        .canvas()
        .graph()
        .get_node_key_by_id(live_one)
        .expect("first member exists at prefix");
    assert_eq!(
        source_canvas.canvas().node_position(historical_one),
        Some(PortablePoint::new(100.0, 200.0)),
        "members shared by both snapshots retain their layout slot"
    );
    assert_eq!(source_canvas.live_canvas().graph().node_count(), 3);
    assert_eq!(
        persisted_truth(source_canvas.live_canvas().graph().to_snapshot()),
        live_truth,
        "scrubbing never rewrites the retained live canvas"
    );
    assert_eq!(journal.replay().node_count(), 3, "the journal remains live");

    source_canvas.return_to_live();
    assert_eq!(source_canvas.selection(), SourceTimeSelection::Live);
    assert_eq!(source_canvas.canvas().graph().node_count(), 3);
    assert_eq!(
        source_canvas.canvas().node_position(live_one_key),
        Some(PortablePoint::new(100.0, 200.0)),
        "returning live restores the original canvas rather than rebuilding it"
    );
}

#[test]
fn source_time_canvas_scrubs_every_canvas_arrangement_without_rewriting_live_truth() {
    use crate::canvas::cartography_scene::{CANVAS_LAYOUT_STRATEGIES, project_canvas_strategy};
    use kernel::graph::{CapturedDelta, GraphJournal, Seq};

    let mut journal = GraphJournal::new();
    for (id, url) in [
        (1, "https://one.arrangement.test/"),
        (2, "https://two.arrangement.test/"),
        (3, "https://three.other.test/"),
        (4, "https://four.other.test/"),
    ] {
        journal.record(CapturedDelta::ReplayAddNodeWithIdIfMissing {
            id: uuid::Uuid::from_u128(id).to_string(),
            url: url.to_string(),
            position: [0.0, 0.0],
        });
    }

    let arrangement_ids = CANVAS_LAYOUT_STRATEGIES
        .iter()
        .map(|(id, _)| *id)
        .chain(std::iter::once("radial.default"));
    let shared_member = uuid::Uuid::from_u128(1);

    for arrangement_id in arrangement_ids {
        let mut source_canvas = SourceTimeCanvas::new(Canvas::with_graph(journal.replay()));
        let focus = source_canvas
            .live_canvas()
            .graph()
            .get_node_key_by_id(shared_member)
            .expect("the shared member exists in the live graph");
        source_canvas
            .live_canvas_mut()
            .set_layout_strategy(Some(arrangement_id.to_string()));
        source_canvas
            .live_canvas_mut()
            .set_selected_members(&[shared_member]);
        let positions = {
            // The canvas passes its own registry (F87).
            let live = source_canvas.live_canvas_mut();
            let extents = live.strategy_extents();
            let (registry, graph) = live.registry_and_graph();
            project_canvas_strategy(
                registry,
                arrangement_id,
                graph,
                Some(focus),
                800,
                600,
                None,
                Some(&extents),
                false,
            )
        };
        assert!(
            !positions.is_empty(),
            "{arrangement_id} has a projection for the live graph"
        );
        source_canvas
            .live_canvas_mut()
            .apply_strategy_positions(&positions);
        source_canvas.frame(800, 600);

        let live_truth = persisted_truth(source_canvas.live_canvas().graph().to_snapshot());
        let live_position = source_canvas
            .live_canvas()
            .node_position(focus)
            .expect("the arrangement placed the shared member");

        assert!(source_canvas.select(&journal, Seq(3)));
        assert_eq!(
            source_canvas.selection(),
            SourceTimeSelection::Historical(Seq(3)),
            "{arrangement_id} keeps the selected source cursor"
        );
        assert_eq!(source_canvas.canvas().graph().node_count(), 3);
        assert_eq!(
            source_canvas.canvas().layout_strategy(),
            Some(arrangement_id),
            "{arrangement_id} survives the source change"
        );
        let historical_key = source_canvas
            .canvas()
            .graph()
            .get_node_key_by_id(shared_member)
            .expect("the shared member exists at the historical prefix");
        assert_eq!(
            source_canvas.canvas().node_position(historical_key),
            Some(live_position),
            "{arrangement_id} retains the shared member slot"
        );
        assert_eq!(
            persisted_truth(source_canvas.live_canvas().graph().to_snapshot()),
            live_truth,
            "{arrangement_id} source scrubbing does not rewrite live truth"
        );

        source_canvas.return_to_live();
        assert_eq!(source_canvas.selection(), SourceTimeSelection::Live);
        assert_eq!(
            source_canvas.canvas().node_position(focus),
            Some(live_position),
            "{arrangement_id} returns to the retained live presentation"
        );
    }
}

#[test]
fn shared_fold_routes_count_cross_fold_cells_once_in_each_direction() {
    use crate::canvas::fold_projection::FoldTraversalDirection;
    use crate::canvas::{FoldEndpoint, FoldRoute};
    let (mut canvas, [root, x, y, other, z]) = two_hierarchies();
    assert!(canvas.assert_relation_between_members(
        x,
        other,
        mere::profile::core::iri(mere::profile::core::ids::REL_CITES)
    ));
    assert!(canvas.assert_relation_between_members(
        y,
        z,
        mere::profile::core::iri(mere::profile::core::ids::REL_QUOTES)
    ));
    assert!(canvas.assert_relation_between_members(
        other,
        x,
        mere::profile::core::iri(mere::profile::core::ids::REL_CITES)
    ));
    let before = persisted_truth(canvas.graph().to_snapshot());
    for id in [root, other] {
        let key = canvas.graph().get_node_key_by_id(id).unwrap();
        assert!(
            canvas
                .collapse_descendants(
                    key,
                    mere::profile::core::ids::FAMILY_CONTAINMENT,
                    FoldTraversalDirection::Outgoing,
                    "shared-routes"
                )
                .is_some()
        );
    }
    assert_eq!(
        canvas.fold_routes(),
        vec![
            FoldRoute {
                from: FoldEndpoint::Fold(0),
                to: FoldEndpoint::Fold(1),
                family: mere::profile::core::ids::FAMILY_SEMANTIC,
                count: 2
            },
            FoldRoute {
                from: FoldEndpoint::Fold(1),
                to: FoldEndpoint::Fold(0),
                family: mere::profile::core::ids::FAMILY_SEMANTIC,
                count: 1
            },
        ]
    );
    assert_eq!(persisted_truth(canvas.graph().to_snapshot()), before);
}
