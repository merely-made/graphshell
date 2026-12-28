use super::*;

fn placed(points: &[(f32, f32)]) -> (Canvas, Vec<NodeKey>) {
    let mut graph = Graph::new();
    let keys = points
        .iter()
        .enumerate()
        .map(|(i, _)| graph.add_node(format!("https://framing.test/{i}"), PortablePoint::zero()))
        .collect::<Vec<_>>();
    let mut canvas = Canvas::with_graph(graph);
    canvas.resize(800, 600);
    for (&key, &(x, y)) in keys.iter().zip(points) {
        canvas.view.set_position(key, Point2D::new(x, y));
    }
    (canvas, keys)
}

fn inside(canvas: &Canvas, key: NodeKey) {
    let (x, y) = canvas.screen_position_of(key).unwrap();
    assert!(
        (0.0..=800.0).contains(&x) && (0.0..=600.0).contains(&y),
        "{x}, {y}"
    );
}

#[test]
fn next_frame_fit_uses_the_drawn_placement_and_leaves_later_pans_alone() {
    let (mut canvas, keys) = placed(&[(0.0, 0.0), (40.0, 0.0)]);
    canvas.set_layout_strategy(Some("test.grid".into()));
    canvas.set_physics_paused(true);
    canvas.apply_strategy_positions(&[
        (keys[0], PortablePoint::new(4000.0, -2600.0)),
        (keys[1], PortablePoint::new(6000.0, -2000.0)),
    ]);
    canvas.fit_visible_on_next_frame();
    canvas.frame(460, 320);
    for key in keys {
        let (x, y) = canvas.screen_position_of(key).unwrap();
        assert!((0.0..460.0).contains(&x) && (0.0..320.0).contains(&y), "{x}, {y}");
    }
    let mut manual = canvas.camera();
    manual.offset.0 += 150.0;
    canvas.set_camera(manual);
    canvas.frame(460, 320);
    assert_eq!(canvas.camera().offset, manual.offset);
}

#[test]
fn visible_fit_frames_forme_boundaries_but_ignores_an_unrelated_scoped_out_forme() {
    let (mut canvas,keys)=placed(&[(0.0,0.0),(30.0,20.0)]);
    let member=canvas.graph.get_node(keys[0]).unwrap().id;
    canvas.set_forme_region(Some(FormeRegion {id:uuid::Uuid::from_u128(42),bounds:[-1600.0,-900.0,1600.0,900.0],cells:vec![FormeCell {member,bounds:[0.0,0.0,1.0,1.0]}],locked:true,visible:true})).unwrap();
    let position=canvas.world_position_of(keys[0]);
    assert!(canvas.fit_visible());
    for point in [(-1600.0,-900.0),(1600.0,-900.0),(1600.0,900.0),(-1600.0,900.0)] {
        let (x,y)=canvas.camera.to_screen(point.into());
        assert!((0.0..=800.0).contains(&x) && (0.0..=600.0).contains(&y),"{x}, {y}");
    }
    assert_eq!(canvas.world_position_of(keys[0]),position);
    let other=canvas.graph.get_node(keys[1]).unwrap().id;
    canvas.scope_to_exact_members([other]);
    assert!(canvas.fit_visible());
    assert!(canvas.camera.zoom>1.0,"an out-of-scope Forme must not shrink the visible node");
}

#[test]
fn visible_fit_ignores_scoped_outlier_and_preserves_positions_and_focus() {
    let (mut canvas, keys) = placed(&[(-250.0, -70.0), (250.0, 70.0), (9000.0, 9000.0)]);
    let ids = keys[..2]
        .iter()
        .map(|&k| canvas.graph.get_node(k).unwrap().id)
        .collect::<Vec<_>>();
    canvas.scope_to_members(ids);
    canvas.select_only(keys[0]);
    canvas.camera.offset = (-9000.0, 2300.0);
    canvas.map_gestures.restore_glide(sceno::Vec2::new(500., -600.));
    canvas.set_view_follow(true);
    let before = keys
        .iter()
        .map(|&k| canvas.world_position_of(k))
        .collect::<Vec<_>>();
    assert!(canvas.fit_visible());
    inside(&canvas, keys[0]);
    inside(&canvas, keys[1]);
    assert!(
        canvas.camera.zoom > 0.8,
        "outlier must not shrink the scoped view"
    );
    assert_eq!(canvas.focused_key(), Some(keys[0]));
    assert_eq!(
        before,
        keys.iter()
            .map(|&k| canvas.world_position_of(k))
            .collect::<Vec<_>>()
    );
    assert!(!canvas.view_follows());
    assert_eq!(canvas.viewport().pan_velocity, (0.0, 0.0));
    assert!(
        !canvas.follow_step(1.0),
        "fit must stay put while physics runs"
    );
}

#[test]
fn selection_fit_frames_all_visible_selected_nodes_without_changing_scope() {
    let (mut canvas, keys) = placed(&[(-400.0, -100.0), (400.0, 100.0), (7000.0, 7000.0)]);
    canvas.selected.extend(keys[..2].iter().copied());
    assert!(canvas.can_fit_selection());
    assert!(canvas.fit_selection());
    inside(&canvas, keys[0]);
    inside(&canvas, keys[1]);
    assert!(!canvas.is_scoped());
    assert_eq!(canvas.selected.len(), 2);
    assert!(canvas.camera.zoom > 0.7);
}

#[test]
fn visible_fit_uses_rotated_and_foreshortened_positions() {
    let (mut canvas, keys) = placed(&[(0.0, -1200.0), (0.0, 1200.0)]);
    canvas.set_yaw(std::f32::consts::FRAC_PI_2);
    canvas.set_tilt(0.55);
    assert!(canvas.fit_visible());
    for key in keys {
        inside(&canvas, key);
    }
    assert_eq!(canvas.yaw(), std::f32::consts::FRAC_PI_2);
    assert_eq!(canvas.tilt(), 0.55);
}

#[test]
fn visible_fit_includes_fold_summary_instead_of_hidden_member_extents() {
    let (mut canvas, keys) = placed(&[(-5000.0, 0.0), (5000.0, 0.0), (100.0, 0.0)]);
    canvas.selected.extend(keys[..2].iter().copied());
    canvas.fold_selected("framing-test").unwrap();
    assert!(canvas.fit_visible());
    assert!(canvas.camera.zoom>1.0,"hidden extents do not shrink the summary");
    let summary = canvas.screen_point_of((0.0, 0.0));
    assert!((0.0..800.0).contains(&summary.0));
    inside(&canvas, keys[2]);
    assert_eq!(canvas.graph.node_count(), 3, "framing is view-only");
}

#[test]
fn empty_nonfinite_and_hidden_selection_leave_viewport_unchanged() {
    let (mut canvas, keys) = placed(&[(f32::NAN, 0.0), (7000.0, 0.0)]);
    let id = canvas.graph.get_node(keys[0]).unwrap().id;
    canvas.scope_to_members([id]);
    canvas.selected.extend(keys.iter().copied());
    canvas.map_gestures.restore_glide(sceno::Vec2::new(11., 13.));
    canvas.set_view_follow(true);
    let before = canvas.viewport();
    assert!(!canvas.can_fit_selection());
    assert!(!canvas.fit_selection());
    assert!(!canvas.fit_visible());
    assert_eq!(canvas.viewport(), before);
    let mut empty = Canvas::new();
    let before = empty.viewport();
    assert!(!empty.fit_visible());
    assert_eq!(empty.viewport(), before);
}

#[test]
fn single_selection_centers_at_natural_size_and_respects_narrow_viewport() {
    let (mut canvas, keys) = placed(&[(8000.0, -6000.0)]);
    canvas.select_only(keys[0]);
    canvas.resize(220, 170);
    assert!(canvas.fit_selection());
    let (x, y) = canvas.screen_position_of(keys[0]).unwrap();
    assert!((x - 110.0).abs() < 0.01 && (y - 85.0).abs() < 0.01);
    assert!(canvas.camera.zoom > 0.1 && canvas.camera.zoom < 1.0);
}

#[test]
fn visible_fit_frames_every_summary_without_hidden_extents() {
    let (mut canvas, keys) = placed(&[
        (-20_000.0, 0.0),
        (18_000.0, 0.0),
        (-18_000.0, 0.0),
        (20_000.0, 0.0),
    ]);
    for pair in keys.chunks(2) {
        canvas.selected.extend(pair.iter().copied());
        canvas.fold_selected("framing-test").unwrap();
    }
    assert!(canvas.fit_visible());
    for center in [(-1000.0, 0.0), (1000.0, 0.0)] {
        let (x, y) = canvas.screen_point_of(center);
        assert!((0.0..800.0).contains(&x) && (0.0..600.0).contains(&y));
    }
    assert!(
        canvas.camera.zoom > 0.3,
        "hidden extents must not determine framing"
    );
    assert_eq!(canvas.fold_records().len(), 2);
}

#[test]
fn member_stand_ins_remain_visible_and_selectable_for_framing() {
    use incipit::curation::{FoldId, FoldRecord, FoldStandIn};
    let (mut canvas, keys) = placed(&[(-200.0, 0.0), (-9000.0, 0.0), (200.0, 0.0), (9000.0, 0.0)]);
    let records = keys
        .chunks(2)
        .enumerate()
        .map(|(i, pair)| {
            let members: Vec<_> = pair
                .iter()
                .map(|&key| canvas.graph.get_node(key).unwrap().id.to_string())
                .collect();
            FoldRecord::new(
                FoldId::new(format!("fold:{i}")),
                "framing-test",
                members.clone(),
                FoldStandIn::Member(members[0].clone()),
                None,
                None,
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
    assert!(canvas.restore_folds(records).is_empty());
    assert!(canvas.fit_visible());
    inside(&canvas, keys[0]);
    inside(&canvas, keys[2]);
    assert!(canvas.camera.zoom>1.0 && canvas.camera.zoom<=MAX_ZOOM);
    canvas.selected.extend([keys[0], keys[1]]);
    assert!(canvas.can_fit_selection());
    assert!(canvas.fit_selection());
    let (x, _) = canvas.screen_position_of(keys[0]).unwrap();
    assert!(
        (x - 400.0).abs() < 0.01,
        "only the visible root is selected for framing"
    );
    canvas.selected.clear();
    canvas.selected.insert(keys[1]);
    assert!(!canvas.can_fit_selection());
    assert!(!canvas.fit_selection());
}

#[test]
fn a_scope_hides_a_fold_without_losing_its_record_or_partial_members() {
    let (mut canvas, keys) = placed(&[(-9000.0, 0.0), (9000.0, 0.0), (100.0, 0.0)]);
    canvas.selected.extend(keys[..2].iter().copied());
    canvas.fold_selected("framing-test").unwrap();
    let roster = [keys[0], keys[2]].map(|key| canvas.graph.get_node(key).unwrap().id);
    canvas.scope_to_exact_members(roster);
    assert!(
        canvas.fold_projections().is_empty(),
        "no partial fold projection"
    );
    assert!(canvas.fold_badges().is_empty());
    assert!(
        canvas.node_in_scope(keys[0]),
        "the scoped member is no longer hidden"
    );
    assert_eq!(canvas.fold_records().len(), 1);
    canvas.scope_to_exact_members([]);
    assert!(
        !canvas.fit_visible(),
        "an exact empty scope stays empty with saved folds"
    );
    canvas.clear_scope();
    assert_eq!(canvas.fold_projections().len(), 1);
}

#[test]
fn small_graph_fit_magnifies_with_padding_and_preserves_source_geometry() {
    let (mut canvas,keys)=placed(&[(-30.0,0.0),(30.0,0.0)]);
    let positions:Vec<_>=keys.iter().map(|key|canvas.view.position_of(*key)).collect();
    canvas.fit_to_content();
    assert!(canvas.camera.zoom>1.0 && canvas.camera.zoom<=MAX_ZOOM);
    for key in &keys {inside(&canvas,*key);}
    assert_eq!(positions,keys.iter().map(|key|canvas.view.position_of(*key)).collect::<Vec<_>>());
    assert!(canvas.fit_selection()==false);assert!(canvas.fit_visible());
    assert!(canvas.camera.zoom>1.0);
}

#[test]
fn a_wide_map_fits_whole_and_the_wheel_stops_there() {
    let (mut canvas, keys) = placed(&[(-50_000.0, 0.0), (50_000.0, 0.0)]);
    assert!(canvas.fit_visible());
    keys.iter().for_each(|key| inside(&canvas, *key));
    let fitted = canvas.camera.zoom;
    assert!(fitted < MIN_ZOOM);
    canvas.zoom_at((400.0, 300.0), 0.5);
    assert!((canvas.camera.zoom - fitted).abs() < 1e-6);
    let (mut small, _) = placed(&[(-30.0, 0.0), (30.0, 0.0)]);
    small.zoom_at((400.0, 300.0), 1e-6);
    assert_eq!(small.camera.zoom, MIN_ZOOM);
}
