use std::collections::{HashMap, HashSet};

use kernel::geometry::PortablePoint;
use kernel::graph::{Graph, NodeKey, apply};

use super::data::{Changed, flags};
use crate::canvas::build::hyperlink;
use crate::canvas::{Canvas, NodeShape};

const CAP: usize = 40;

fn grid_canvas() -> (Canvas, Vec<NodeKey>) {
    let mut graph = Graph::new();
    let keys: Vec<NodeKey> = (0..500)
        .map(|i| {
            let at =
                PortablePoint::new(20.0 + (i % 25) as f32 * 38.0, 20.0 + (i / 25) as f32 * 38.0);
            apply::add_node(&mut graph, None, format!("mere://n/{i}"), at)
        })
        .collect();
    for pair in [(0, 1), (1, 2), (30, 31)] {
        let _ = apply::assert_relation(&mut graph, keys[pair.0], keys[pair.1], hyperlink());
    }
    let mut canvas = Canvas::with_graph(graph);
    canvas.resize(1000, 800);
    canvas.reseed();
    canvas.node_tier.forced = true;
    canvas.set_max_dom_gnodes(CAP);
    (canvas, keys)
}

fn holders(canvas: &Canvas) -> HashMap<NodeKey, usize> {
    canvas.node_tier.assigner.holders().map(|(id, slot)| (canvas.map_scene.page(id).unwrap(), slot)).collect()
}

fn farthest_on_screen(canvas: &Canvas, keys: &[NodeKey]) -> NodeKey {
    keys.iter()
        .copied()
        .filter_map(|key| Some((key, canvas.node_billboard(key)?.center)))
        .filter(|(_, c)| c.x > 0.0 && c.y > 0.0 && c.x < 1000.0 && c.y < 800.0)
        .max_by(|a, b| {
            let d =
                |c: euclid::default::Point2D<f32>| (c.x - 500.0).powi(2) + (c.y - 400.0).powi(2);
            d(a.1).total_cmp(&d(b.1))
        })
        .map(|(key, _)| key)
        .expect("a node on screen")
}

#[test]
fn the_pool_is_bounded_and_every_other_node_is_gpu_only() {
    let (mut canvas, keys) = grid_canvas();
    canvas.frame(1000, 800);
    assert_eq!(canvas.node_tier.assigner.len(), CAP);
    let shown = canvas
        .node_tier
        .dom
        .iter()
        .filter(|slot| !slot.hidden)
        .count();
    assert_eq!(shown, CAP);
    let held: HashSet<NodeKey> = holders(&canvas).into_keys().collect();
    assert!(keys.iter().filter(|key| !held.contains(key)).count() >= 400);
    assert!(
        canvas
            .node_tier
            .dom
            .iter()
            .filter(|slot| !slot.hidden)
            .all(|slot| !slot.label.is_empty())
    );
}

#[test]
fn the_selected_node_holds_a_gnode_and_assignment_is_stable_across_frames() {
    let (mut canvas, keys) = grid_canvas();
    canvas.frame(1000, 800);
    let far = farthest_on_screen(&canvas, &keys);
    canvas.select_only(far);
    canvas.frame(1000, 800);
    assert!(canvas.page_element(far).is_some());
    let before = holders(&canvas);
    canvas.frame(1000, 800);
    assert_eq!(holders(&canvas), before, "a still scene moves no gnode");
}

#[test]
fn tiny_nodes_lose_their_gnodes_except_the_selected() {
    let (mut canvas, keys) = grid_canvas();
    canvas.frame(1000, 800);
    let far = farthest_on_screen(&canvas, &keys);
    canvas.select_only(far);
    canvas.camera.zoom = 0.15;
    canvas.camera.offset = (400.0, 300.0);
    canvas.frame(1000, 800);
    let held: Vec<NodeKey> = holders(&canvas).into_keys().collect();
    assert_eq!(held, vec![far]);
    assert_eq!(
        canvas
            .node_tier
            .dom
            .iter()
            .filter(|slot| !slot.hidden)
            .count(),
        1
    );
}

#[test]
fn rows_carry_shape_state_and_flags_and_links_name_both_ends() {
    let (mut canvas, keys) = grid_canvas();
    canvas.set_node_shapes(HashMap::from([(
        canvas.graph.get_node(keys[5]).unwrap().id,
        NodeShape::Hexagon,
    )]));
    canvas.frame(1000, 800);
    let far = farthest_on_screen(&canvas, &keys);
    canvas.select_only(far);
    canvas.frame(1000, 800);
    let cpu = &canvas.node_tier.cpu;
    let attr = |key: NodeKey| -> [u32; 4] {
        let at = key.index() * 4;
        cpu.attrs[at..at + 4].try_into().unwrap()
    };
    let bits = |key: NodeKey| cpu.flags_of(key.index());
    let seen = flags::VISIBLE | flags::LINKED;
    assert_eq!(bits(far), seen | flags::LOUD, "its element draws the body");
    // The packed grid includes cards above visible faces. They belong
    // to the ordered paint list instead of the texture behind that list.
    let mut gpu = 0;
    for &key in &keys {
        let direct = canvas.looks.marks(key) & crate::canvas::node_looks::marks::DIRECT != 0;
        let texture = canvas.page_element(key).is_none() && !direct;
        let expected = if texture { seen | flags::BODY } else { seen };
        assert_eq!(bits(key) & !flags::LOUD, expected, "{key:?}");
        gpu += usize::from(texture);
    }
    assert!(gpu > 0);
    assert_eq!(attr(keys[5])[3] & 3, super::data::shape::HEXAGON);
    assert_eq!(attr(far)[2] & 0xffffff, 232 | 150 << 8 | 40 << 16);
    assert_eq!(cpu.order.len(), keys.len());
    assert_eq!(cpu.links.len(), 12);
    let ends: HashSet<(u32, u32)> = cpu
        .links
        .chunks(4)
        .map(|l| (l[0].min(l[1]), l[0].max(l[1])))
        .collect();
    let row = |i: usize| keys[i].index() as u32;
    assert!(ends.contains(&(row(0).min(row(1)), row(0).max(row(1)))));
}

#[test]
fn a_still_frame_changes_no_rows_and_a_selection_changes_only_a_few() {
    let (mut canvas, keys) = grid_canvas();
    canvas.set_physics_paused(true);
    canvas.frame(1000, 800);
    canvas.frame(1000, 800);
    let settle = |canvas: &mut Canvas| {
        let cpu = &mut canvas.node_tier.cpu;
        let attrs = std::mem::take(&mut cpu.attrs_changed);
        let others = cpu.positions_changed || cpu.order_changed || cpu.links_changed;
        cpu.positions_changed = false;
        cpu.order_changed = false;
        cpu.links_changed = false;
        (attrs, others)
    };
    settle(&mut canvas);
    let builds = canvas.looks.builds();
    canvas.frame(1000, 800);
    assert_eq!(settle(&mut canvas), (Changed::Nothing, false));
    canvas.camera.offset.0 += 3.0;
    canvas.frame(1000, 800);
    let (_, others) = settle(&mut canvas);
    assert!(!others, "a pan moves the camera and nothing else");
    canvas.select_only(keys[7]);
    canvas.frame(1000, 800);
    let (attrs, others) = settle(&mut canvas);
    let Changed::Rows(rows) = attrs else {
        panic!("a selection patches rows: {attrs:?}");
    };
    assert!(rows.contains(&(keys[7].index() as u32)) && rows.len() <= 4);
    assert!(!others);
    assert_eq!(canvas.looks.builds(), builds, "no page's own look changed");
}

#[test]
fn node_body_rect_reads_the_dom_for_a_gnode_and_the_billboard_for_the_rest() {
    let (mut canvas, keys) = grid_canvas();
    canvas.frame(1000, 800);
    let held = *holders(&canvas).keys().next().unwrap();
    let plain = keys
        .iter()
        .copied()
        .find(|key| {
            canvas.page_element(*key).is_none()
                && canvas.node_billboard(*key).is_some_and(|b| {
                    let r = b.screen_rect();
                    r.min.x > 0.0 && r.min.y > 0.0 && r.max.x < 1000.0 && r.max.y < 800.0
                })
        })
        .unwrap();
    let rect = canvas
        .node_body_rect(plain)
        .expect("a drawn node has a rect");
    let body = canvas.node_billboard(plain).unwrap().screen_rect();
    assert_eq!(rect, (body.min.x, body.min.y, body.max.x, body.max.y));
    let dom = canvas.node_body_rect(held).expect("a gnode has a rect");
    let held_body = canvas.node_billboard(held).unwrap().screen_rect();
    assert!((dom.0 - held_body.min.x).abs() < 1.0 && (dom.2 - held_body.max.x).abs() < 1.0);
    canvas.camera.offset = (5000.0, 5000.0);
    canvas.frame(1000, 800);
    assert_eq!(canvas.node_body_rect(plain), None);
}

#[test]
fn turning_the_tier_off_keeps_the_same_elements() {
    let (mut canvas, _) = grid_canvas();
    canvas.set_physics_paused(true);
    canvas.frame(1000, 800);
    let before = holders(&canvas);
    canvas.node_tier.forced = false;
    let (scene, _) = canvas.frame(1000, 800);
    assert_eq!(holders(&canvas), before);
    let painted = scene
        .iter_shapes()
        .filter(|shape| shape.fill_color.is_some())
        .count()
        + scene
            .ops
            .iter()
            .filter(|op| matches!(op, netrender::SceneOp::Rect(_)))
            .count();
    assert!(painted > 200, "the other bodies are painted: {painted}");
}

#[test]
fn swapping_one_hidden_link_for_another_rebuilds_the_link_list() {
    let (mut canvas, keys) = grid_canvas();
    let segments = crate::canvas::edge_cells::visible_link_segments_with_assertion_hides(
        &canvas.graph,
        &canvas.view,
        &HashSet::new(),
        &HashSet::new(),
        &HashSet::new(),
        |_| 1.0,
    );
    let link_of = |a: usize, b: usize| {
        segments
            .iter()
            .find(|s| {
                let ends = (s.appearance.display_from, s.appearance.display_to);
                ends == (keys[a], keys[b]) || ends == (keys[b], keys[a])
            })
            .map(|s| s.appearance.key.clone())
            .expect("the link is visible")
    };
    let (first, second) = (link_of(0, 1), link_of(30, 31));
    let drawn = |canvas: &Canvas, a: usize, b: usize| {
        let cpu = &canvas.node_tier.cpu;
        let (sa, sb) = (keys[a].index() as u32, keys[b].index() as u32);
        cpu.links
            .chunks(4)
            .any(|l| (l[0], l[1]) == (sa, sb) || (l[0], l[1]) == (sb, sa))
    };
    canvas.set_hidden_link_keys([first.clone()]);
    canvas.frame(1000, 800);
    assert!(!drawn(&canvas, 0, 1) && drawn(&canvas, 30, 31));
    canvas.set_hidden_link_keys([second]);
    canvas.frame(1000, 800);
    assert!(drawn(&canvas, 0, 1) && !drawn(&canvas, 30, 31));
}

#[test]
fn a_retired_instance_cannot_upload_the_pages_old_look_or_location() {
    let (mut canvas, keys) = grid_canvas();
    canvas.frame(1000, 800);
    let key = keys[5];
    let row = key.index();
    let shown = super::ShownPages::default();
    let position = |canvas: &Canvas| {
        canvas.map_scene.upload_positions(&canvas.places)
            .skip(4 * row).take(4).collect::<Vec<_>>()
    };
    let body = |canvas: &Canvas| {
        canvas.map_scene.upload_body(row, &canvas.looks, &shown)
            .map(|body| body.solid.side)
    };
    let id = canvas.map_scene.primary(key).unwrap();
    assert_eq!(body(&canvas), Some(canvas.map_scene.solid(id).unwrap().side));
    assert_ne!(position(&canvas), [0; 4]);

    // A graph row and its cached look alone no longer suffice.
    canvas.map_scene.retire(key);
    assert!(canvas.looks.look(key).is_some());
    assert!(canvas.places.get(key).is_some());
    assert_eq!(body(&canvas), None);
    assert_eq!(position(&canvas), [0; 4]);
}
