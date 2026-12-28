use super::*;
use crate::canvas::{CameraView, build::hyperlink};
use euclid::default::Point2D;
use kernel::geometry::PortablePoint;
use kernel::graph::{Graph, fixtures::GraphFixtures};
use scenograph::{PinScope, ScopedPinBook};

fn grid(n: usize) -> (Canvas, Vec<NodeKey>) {
    let mut graph = Graph::new();
    let mut pages = vec![];
    let mut slots = vec![];
    for i in 0..n {
        let at = PortablePoint::new((i % 10) as f32 * 140., (i / 10) as f32 * 140.);
        let page = graph.add_node(format!("https://spatial-{i}.example"), at);
        pages.push(page);
        slots.push((page, at));
        if i > 0 {
            graph.assert_relation(pages[i - 1], page, hyperlink());
        }
    }
    let mut canvas = Canvas::with_graph(graph);
    canvas.set_physics_paused(true);
    canvas.set_layout_strategy(Some("test.map".into()));
    canvas.apply_strategy_positions(&slots);
    canvas.apply_strategy_to_view();
    canvas.set_camera(CameraView {
        offset: (200., 200.),
        zoom: 1.,
    });
    (canvas, pages)
}

fn item(c: &Canvas, key: NodeKey) -> ItemRef {
    c.map_items(c.member_of(key).unwrap()).next().unwrap()
}

fn locations(c: &Canvas, pages: &[NodeKey]) -> Vec<Point2D<f32>> {
    pages
        .iter()
        .map(|&k| c.view.position_of(k).unwrap())
        .collect()
}

#[test]
fn reversible_focus_keeps_homes_then_commits_one_drag_without_a_pin() {
    let (mut c, k) = grid(15);
    let before = locations(&c, &k);
    let root = item(&c, k[0]);
    c.set_content_affinity(Some(vec![(k[0], k[4], 1.)]));
    c.configure_map_focus(Default::default(), Default::default(), true);
    assert!(c.begin_map_focus(root));
    c.frame(1000, 800);
    for &i in &[1, 4] {
        assert_ne!(c.world_position_of(k[i]), Some(before[i]));
    }
    c.wheel(20., 10.);
    assert!(c.end_map_focus());
    assert_eq!(locations(&c, &k), before);
    assert!(c.map_scene.spatial.positions.is_empty());
    assert!(c.begin_map_focus(root));
    let moved = item(&c, k[1]);
    assert!(c.move_presented_item(moved.id, before[2]));
    assert!(c.end_map_focus());
    assert_eq!(c.view.position_of(k[1]), Some(before[2]));
    assert_ne!(c.view.position_of(k[2]), Some(before[2]));
    assert_eq!(c.view.position_of(k[14]), Some(before[14]));
    assert!(!c.pinned_nodes.contains(&k[1]));
    let mut pins = ScopedPinBook::default();
    assert!(c.begin_map_focus(root));
    assert!(c.set_focus_pin(root, PinScope::Occurrence, &mut pins, true));
    assert_eq!(pins.occurrence_pins().len(), 1);
    assert!(c.set_focus_pin(root, PinScope::Occurrence, &mut pins, false));
    assert!(c.end_map_focus());
}

#[test]
fn focus_commands_are_separate_from_fit_and_seed_checkpoints() {
    use crate::canvas::controls::CanvasCommand;
    let (mut c, k) = grid(12);
    let size = (1000, 800);
    c.configure_map_focus(Default::default(), Default::default(), true);
    c.select_only(k[0]);
    c.set_seed();
    let before = locations(&c, &k);
    let camera = c.camera();
    CanvasCommand::SetMapFocus(true).apply(&mut c, size);
    assert!(c.map_focus_active());
    assert_eq!(c.camera(), camera);
    CanvasCommand::FitSelection.apply(&mut c, size);
    assert!(c.map_focus_active());
    let action = c.action_of_member(c.member_of(k[1]).unwrap()).unwrap();
    assert!(c.begin_described_move(action));
    assert!(c.key_move_by(18., 7.));
    assert!(c.end_key_move(true));
    c.clear_selection();
    CanvasCommand::SetMapFocus(false).apply(&mut c, size);
    assert!(!c.map_focus_active());
    assert_ne!(c.view.position_of(k[1]), Some(before[1]));
    c.reset_to_seed();
    assert_eq!(locations(&c, &k), before);
}

#[test]
fn hidden_pages_ride_one_summary_then_rejoin_on_explicit_expansion() {
    let (mut c, k) = grid(12);
    c.select_only(k[1]);
    for &p in &k[2..=8] {
        assert!(c.toggle_select_member(c.member_of(p).unwrap()));
    }
    let fold = c.fold_selected("map.motion").unwrap();
    let leader = c.map_scene.fold_motion.body_of[&k[1]];
    assert!(
        k[1..=8]
            .iter()
            .all(|key| c.map_scene.fold_motion.body_of[key] == leader)
    );
    assert_eq!(c.controller_edges().len(), 4);
    let before = locations(&c, &k);
    c.prepare_summary_step();
    let by = euclid::default::Vector2D::new(45., -22.);
    let center = c.view.position_of(leader).unwrap();
    c.view.set_position(leader, center + by);
    c.carry_summary_riders();
    for i in 1..=8 {
        assert_eq!(c.view.position_of(k[i]), Some(before[i] + by));
    }
    assert!(c.begin_map_focus(item(&c, k[0])));
    assert_ne!(c.fold_summary_centers()[0], center + by);
    assert_eq!(c.fold_projections()[0].members.len(), 8);
    assert!(c.expand_fold(&fold));
    assert!(c.map_scene.fold_motion.body_of.is_empty());
    assert_eq!(c.controller_edges().len(), 11);
    assert!(c.end_map_focus());
    assert!(c.undo_fold());
    assert_eq!(c.fold_projections()[0].members.len(), 8);
    assert!(c.redo_fold());
    assert!(c.fold_projections().is_empty());
    assert!(c.map_scene.fold_motion.body_of.is_empty());
    assert_eq!(c.controller_edges().len(), 11);
}

#[test]
fn unrelated_arrivals_freeze_the_prior_layout_only_for_placement() {
    for paused in [false, true] {
        for selected in [false, true] {
            let (mut c, k) = grid(4);
            c.set_physics_paused(paused);
            let first = c.member_of(k[0]).unwrap();
            let second = c.member_of(k[1]).unwrap();
            c.seed_cartography([(first, (0., 0.)), (second, (23., 11.))]);
            c.set_member_role(first, Some(seiche::Role::Pinned));
            if selected {
                c.select_only(k[0]);
            } else {
                c.clear_selection();
            }
            let before = locations(&c, &k);
            let roles = c.arrangement_roles().clone();
            let mut added = vec![];
            assert!(c.ingest_graph(|graph| {
                for _ in 0..2 {
                    added.push(
                        graph.add_node("https://repeat.example".into(), PortablePoint::zero()),
                    );
                }
                true
            }));
            assert_ne!(added[0], added[1]);
            assert_eq!(locations(&c, &k), before);
            assert_eq!(*c.arrangement_roles(), roles);
            for &a in &added {
                for &b in k.iter().chain(&added).filter(|&&b| a != b) {
                    let d = c.view.position_of(a).unwrap() - c.view.position_of(b).unwrap();
                    assert!(d.x.abs().max(d.y.abs()) >= 36. - 0.01, "{a:?} {b:?} {d:?}");
                }
            }
            let placed = locations(&c, &added);
            c.place_arrivals(None, &[added[1], added[0], added[1]]);
            assert_eq!(locations(&c, &added), placed);
            assert_eq!(locations(&c, &k), before);
        }
    }
}

#[test]
fn a_mixed_batch_moves_existing_bodies_exactly_as_the_linked_edit_alone() {
    let run = |mixed| {
        let (mut c, mut k) = grid(4);
        let first = c.member_of(k[0]).unwrap();
        let second = c.member_of(k[1]).unwrap();
        c.seed_cartography([(first, (0., 0.)), (second, (23., 11.))]);
        c.set_member_role(first, Some(seiche::Role::Pinned));
        c.select_only(k[0]);
        let before = locations(&c, &k);
        assert!(c.ingest_graph(|graph| {
            if mixed {
                graph.add_node("https://separate.example".into(), PortablePoint::zero());
            }
            let linked = graph.add_node("https://linked.example".into(), PortablePoint::zero());
            graph.assert_relation(linked, k[0], hyperlink());
            k.push(linked);
            true
        }));
        let after = locations(&c, &k);
        assert_eq!(after[0], before[0]);
        assert_ne!(after[1], before[1], "a real edge still relaxes the overlap");
        after
    };
    assert_eq!(run(true), run(false));
}

#[test]
fn graph_arrivals_and_expansion_stay_local_on_both_map_sizes() {
    for n in [100, 1000] {
        for count in 1..=8 {
            let (mut c, k) = grid(n);
            let before = locations(&c, &k);
            let mut fresh = Vec::new();
            assert!(c.ingest_graph(|graph| {
                for i in 0..count {
                    let page = graph.add_node(
                        format!("https://arrival-{i}.example"),
                        PortablePoint::zero(),
                    );
                    graph.assert_relation(k[22], page, hyperlink());
                    fresh.push(page);
                }
                true
            }));
            let displaced = |c: &Canvas| {
                locations(c, &k)
                    .iter()
                    .zip(&before)
                    .filter(|(a, b)| (**a - **b).length() > 1.)
                    .count()
            };
            let inserted = displaced(&c);
            assert!(inserted * 4 <= n);
            let linked = c.controller_edges();
            let clear = |c: &Canvas, pages: &[NodeKey]| {
                for &a in pages {
                    let at = c.view.position_of(a).unwrap();
                    for &b in k.iter().chain(&fresh) {
                        if a == b {
                            continue;
                        }
                        let delta = at - c.view.position_of(b).unwrap();
                        let size = (c.node_size(a) + c.node_size(b)) * 0.5;
                        if linked.contains(&(a, b)) || linked.contains(&(b, a)) {
                            if delta.x.abs().max(delta.y.abs()) + 0.01 < size {
                                eprintln!("linked overlap {n}/{count} {a:?} {b:?} {delta:?}");
                            }
                            continue;
                        }
                        assert!(
                            delta.x.abs().max(delta.y.abs()) + 0.01 >= size,
                            "{n}/{count} {a:?} and {b:?} at {delta:?}, need {size}"
                        );
                    }
                }
            };
            clear(&c, &fresh);
            if count == 8 {
                compare_crossings(&c, n, "insert");
            }
            c.select_only(k[21]);
            for &p in &k[22..29] {
                assert!(c.toggle_select_member(c.member_of(p).unwrap()));
            }
            let fold = c.fold_selected("map.local").unwrap();
            assert!(c.expand_fold(&fold));
            assert!(displaced(&c) * 100 <= n * 45);
            clear(&c, &k[21..29]);
            if count == 8 {
                compare_crossings(&c, n, "unfold");
            }
            eprintln!(
                "Map n={n} new={count} displaced={inserted} after expansion={}",
                displaced(&c)
            );
        }
    }
}

fn compare_crossings(c: &Canvas, n: usize, edit: &str) {
    let scene = c.edit_layout(None, &[]).scene;
    assert_eq!(scenomise::count_non_linked_overlaps(&scene), 0);
    let mut score = sceno::Score::new(sceno::Arrangement::Spiral(sceno::Spiral {
        spacing: 56.,
        ..Default::default()
    }));
    score.items = scene
        .items
        .iter()
        .enumerate()
        .map(|(i, item)| sceno::ScoreItem {
            source: scene.sources[item.source.0 as usize].clone(),
            ordinal: i as u32,
            footprint: item.footprint.clone(),
            representation: item.representation.clone(),
            placement: sceno::Placement::Ordinal,
            layer: item.layer,
            visible: item.visible,
            axis: None,
            embedding: None,
            weight: None,
        })
        .collect();
    let mut fresh = scenomise::solve(&score);
    fresh.relations.clone_from(&scene.relations);
    scenomise::relax(
        &mut fresh,
        &scenomise::Relaxation {
            steps: 30,
            ..Default::default()
        },
    );
    let after = scenomise::count_edge_crossings(&scene);
    let baseline = scenomise::count_edge_crossings(&fresh);
    eprintln!("Map crossings {n} {edit} {after}/{baseline}");
    assert!(after <= 2 * baseline.max(1));
}
