use std::collections::HashMap;

use euclid::default::Point2D;
use kernel::geometry::PortablePoint;
use kernel::graph::fixtures::GraphFixtures;
use kernel::graph::{Graph, NodeKey};
use paint_list_api::{LayoutRect, PaintCmd};
use scenograph::suggestion::{SuggestionMark, SuggestionSettings};

use super::super::bodies::ScreenBody;
use crate::canvas::node_looks::marks;
use crate::canvas::{Canvas, NodeShape, NodeState, palette};

fn spread(count: usize, step: f32) -> (Canvas, Vec<NodeKey>) {
    let mut graph = Graph::new();
    let keys: Vec<_> = (0..count)
        .map(|i| graph.add_node(format!("https://a.example/{i}"), PortablePoint::zero()))
        .collect();
    let mut canvas = Canvas::with_graph(graph);
    canvas.resize(800, 600);
    canvas.recenter();
    canvas.set_physics_paused(true);
    canvas.cursor_moved(-10_000.0, -10_000.0);
    let row = 20;
    for (index, key) in keys.iter().enumerate() {
        let at = Point2D::new(
            ((index % row) as f32 - 9.5) * step,
            ((index / row) as f32 - 7.0) * step,
        );
        canvas.view.set_position(*key, at);
    }
    (canvas, keys)
}

fn id(canvas: &Canvas, key: NodeKey) -> uuid::Uuid {
    canvas.graph().get_node(key).unwrap().id
}

fn bodies_of(canvas: &mut Canvas) -> Vec<ScreenBody> {
    canvas.refresh_looks();
    canvas.screen_bodies((800, 600), &Default::default())
}

fn painted(canvas: &mut Canvas, key: NodeKey) -> Vec<([u8; 3], f32, LayoutRect, bool)> {
    let bodies = bodies_of(canvas);
    let body: Vec<_> = bodies
        .into_iter()
        .filter(|body| canvas.map_scene.page(body.instance) == Some(key))
        .collect();
    assert_eq!(body.len(), 1, "the page is on screen");
    canvas
        .body_cmds(&body)
        .into_iter()
        .map(|cmd| {
            let (bounds, color, filled) = match cmd {
                PaintCmd::DrawRect(rect) => (rect.placement.bounds, rect.color, true),
                PaintCmd::DrawPath(path) => (
                    path.placement.bounds,
                    path.fill
                        .or(path.stroke.map(|stroke| stroke.color))
                        .unwrap(),
                    path.fill.is_some(),
                ),
                other => panic!("a body is a shape: {other:?}"),
            };
            let rgb = [color.r, color.g, color.b].map(|part| (part * 255.0).round() as u8);
            (rgb, color.a, bounds, filled)
        })
        .collect()
}

#[test]
fn pages_past_the_element_limit_are_painted_once_in_their_own_colour() {
    let (mut canvas, keys) = spread(300, 38.0);
    canvas.set_max_dom_gnodes(40);
    let states = HashMap::from([(id(&canvas, keys[0]), NodeState::Open)]);
    canvas.set_node_states(states);
    canvas.frame(800, 600);
    let mut bodies = bodies_of(&mut canvas);
    let seated = canvas.seat_bodies(&mut bodies);
    assert_eq!(seated.len(), 40);
    assert_eq!(canvas.body_cmds(&bodies).len(), bodies.len() - 40);
    let open = painted(&mut canvas, keys[0]);
    assert_eq!(open.len(), 1);
    assert_eq!((open[0].0, open[0].1), (palette::OPEN.bg, 1.0));
    let body = canvas.node_billboard(keys[0]).unwrap().screen_rect();
    assert_eq!(open[0].2.min.x, body.min.x);
    assert_eq!(open[0].2.max.y, body.max.y);
}

#[test]
fn every_shape_paints_inside_its_own_box() {
    let (mut canvas, keys) = spread(20, 38.0);
    for shape in [
        NodeShape::Square,
        NodeShape::RoundedSquare,
        NodeShape::Circle,
        NodeShape::Diamond,
        NodeShape::Hexagon,
    ] {
        canvas.set_node_shapes(HashMap::from([(id(&canvas, keys[3]), shape)]));
        let shapes = bodies_of(&mut canvas);
        let body = shapes
            .iter()
            .find(|body| canvas.map_scene.page(body.instance) == Some(keys[3]))
            .unwrap();
        let cmds = canvas.body_cmds(std::slice::from_ref(body));
        assert_eq!(cmds.len(), 1, "{shape:?}");
        match &cmds[0] {
            PaintCmd::DrawRect(_) => assert_eq!(shape, NodeShape::Square),
            PaintCmd::DrawPath(path) => {
                assert_ne!(shape, NodeShape::Square);
                let bounds = path.placement.bounds;
                let inside = |p: &paint_list_api::LayoutPoint| {
                    p.x >= bounds.min.x - 0.01
                        && p.x <= bounds.max.x + 0.01
                        && p.y >= bounds.min.y - 0.01
                        && p.y <= bounds.max.y + 0.01
                };
                assert!(path.path.commands.iter().all(|command| match command {
                    paint_list_api::PathCommand::MoveTo(p)
                    | paint_list_api::PathCommand::LineTo(p) => inside(p),
                    paint_list_api::PathCommand::CurveTo {
                        control1,
                        control2,
                        to,
                    } => inside(control1) && inside(control2) && inside(to),
                    _ => true,
                }));
            },
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn the_grammar_marks_reach_painted_bodies() {
    let (mut canvas, keys) = spread(20, 38.0);
    canvas.set_graph_grammar(true);
    let caption = [20, 30, 40];
    canvas.set_caption_color(Some(caption));
    let site = [200, 100, 50];
    canvas.set_category_colors([site]);
    canvas.set_suggestion_settings(SuggestionSettings {
        on: true,
        mark: SuggestionMark::Dot,
        ..SuggestionSettings::default()
    });
    canvas.set_suggested_members([id(&canvas, keys[4])]);
    canvas.select_member(id(&canvas, keys[1]));
    canvas.select_member(id(&canvas, keys[2]));

    let ambient = painted(&mut canvas, keys[8]);
    assert_eq!(ambient.len(), 1);
    assert_eq!((ambient[0].0, ambient[0].1), (site, 1.0));

    let selected = painted(&mut canvas, keys[2]);
    assert_eq!(selected.len(), 2, "a ring under the body");
    assert_eq!(
        (selected[0].0, selected[1].0),
        (caption, palette::SELECTED.bg)
    );
    assert!((selected[0].2.min.x - (selected[1].2.min.x - 2.0)).abs() < 0.01);

    let retained = painted(&mut canvas, keys[1]);
    assert_eq!(retained.len(), 2, "a line along the bottom");
    assert_eq!((retained[0].0, retained[1].0), (site, caption));
    assert!((retained[1].2.min.y - (retained[1].2.max.y - 2.0)).abs() < 0.01);

    let dot = painted(&mut canvas, keys[4]);
    assert_eq!(dot.len(), 1);
    assert_eq!(dot[0].0, caption);
    assert!((dot[0].1 - 0.6).abs() < 0.001);
    let side = canvas.node_size(keys[4]) * 0.45;
    assert!((dot[0].2.max.x - dot[0].2.min.x - side).abs() < 0.01);

    canvas.set_suggestion_settings(SuggestionSettings {
        on: true,
        mark: SuggestionMark::Ring,
        ..SuggestionSettings::default()
    });
    canvas.set_suggested_members([id(&canvas, keys[4])]);
    let ring = painted(&mut canvas, keys[4]);
    assert_eq!(ring.len(), 1);
    assert_eq!((ring[0].0, ring[0].3), (caption, false));
}

#[test]
fn a_full_view_seats_the_marked_then_the_captioned_then_the_near() {
    let (mut canvas, keys) = spread(300, 38.0);
    canvas.set_max_dom_gnodes(12);
    canvas.set_label_budget(3);
    canvas.select_only(keys[299]);
    canvas.refresh_looks();
    canvas.update_node_document();
    let mut bodies = canvas.screen_bodies((800, 600), &Default::default());
    canvas.label_bodies(&mut bodies);
    let labelled = bodies.iter().filter(|b| b.has(marks::LABELLED)).count();
    assert_eq!(labelled, 3);
    let chosen = canvas.seat_bodies(&mut bodies);
    assert_eq!(chosen.len(), 12);
    assert_eq!(
        canvas.map_scene.page(bodies[chosen[0]].instance),
        Some(keys[299]),
        "the selected page is first"
    );
    assert!(
        bodies
            .iter()
            .filter(|body| body.has(marks::LABELLED))
            .all(|body| body.has(marks::SEATED))
    );
    canvas.set_max_dom_gnodes(64);
    canvas.camera.zoom = 0.2;
    canvas.refresh_looks();
    canvas.update_node_document();
    let mut bodies = canvas.screen_bodies((800, 600), &Default::default());
    let chosen = canvas.seat_bodies(&mut bodies);
    assert_eq!(chosen.len(), 1, "tiny pages need no element");
}

#[test]
fn a_nearer_body_covers_the_far_face_it_takes_the_click_from() {
    use crate::canvas::{DerivedFacePalette, Face};
    let (mut canvas, keys) = spread(2, 1.);
    // The far page at the centre gets the one pooled element, and
    // the nearer page is painted directly.
    canvas.set_max_dom_gnodes(1);
    canvas.land_paused_positions(&[
        (keys[0], PortablePoint::zero()),
        (keys[1], PortablePoint::new(0., 1.)),
    ]);
    canvas.set_derived_face_palette(DerivedFacePalette::new([[255, 0, 0, 255]; 8]));
    canvas.set_node_face(id(&canvas, keys[1]), Face::Bare);
    canvas.set_node_shapes(HashMap::from([(id(&canvas, keys[1]), NodeShape::Square)]));
    let cmds = canvas.embedded_graph_paint(800, 600);
    let near = canvas.node_billboard(keys[1]).unwrap();
    assert_eq!(
        canvas.pick_at((near.center.x, near.center.y)),
        Some(keys[1])
    );
    let face = cmds
        .iter()
        .rposition(|cmd| {
            matches!(cmd, PaintCmd::DrawPath(p)
        if p.fill.is_some_and(|c| c.r == 1. && c.g == 0. && c.b == 0.))
        })
        .expect("red far face");
    let body = cmds
        .iter()
        .rposition(|cmd| {
            matches!(cmd, PaintCmd::DrawRect(r)
        if r.placement.bounds.to_untyped() == near.screen_rect())
        })
        .expect("near body");
    assert!(body > face, "near body at {body}, far face at {face}");
}

#[test]
fn seats_and_direct_items_paint_in_one_order_even_on_depth_ties() {
    use crate::canvas::{DerivedFacePalette, Face};
    for seats in [0, 1, 2, 3] {
        let (mut canvas, keys) = spread(3, 1.);
        canvas.node_tier.max_dom = seats;
        canvas.set_derived_face_palette(DerivedFacePalette::new([[255, 0, 0, 255]; 8]));
        canvas.land_paused_positions(&[
            (keys[0], PortablePoint::new(2., 0.)),
            (keys[1], PortablePoint::new(1., 0.)),
            (keys[2], PortablePoint::zero()),
        ]);
        for (i, &page) in keys.iter().enumerate() {
            canvas.set_node_face(
                id(&canvas, page),
                if i == 1 { Face::Derived } else { Face::Bare },
            );
        }
        canvas.set_node_shapes(
            keys.iter()
                .map(|&k| (id(&canvas, k), NodeShape::Square))
                .collect(),
        );
        let cmds = canvas.embedded_graph_paint(800, 600);
        let body = canvas.node_billboard(keys[2]).unwrap();
        assert_eq!(
            canvas.pick_at((body.center.x, body.center.y)),
            Some(keys[2])
        );
        let face = cmds
            .iter()
            .position(|cmd| {
                matches!(cmd,PaintCmd::DrawPath(p)
            if p.fill.is_some_and(|c| c.r==1. && c.g==0. && c.b==0.))
            })
            .expect("middle face");
        let side = body.screen_rect().width();
        let painted: Vec<_> = cmds
            .iter()
            .enumerate()
            .filter_map(|(i, cmd)| match cmd {
                PaintCmd::DrawRect(r)
                    if (r.placement.bounds.width() - side).abs() < 0.01
                        && (r.placement.bounds.height() - side).abs() < 0.01 =>
                {
                    Some(i)
                },
                _ => None,
            })
            .collect();
        assert_eq!(painted.len(), 3, "{seats} seats: {painted:?}");
        assert!(
            painted[1] < face && face < painted[2],
            "{seats} seats: {painted:?}, face {face}"
        );
    }
}

#[test]
fn only_the_body_above_an_earlier_face_leaves_the_gpu_pass() {
    use crate::canvas::Face;
    let (mut canvas, keys) = spread(3, 1.);
    canvas.node_tier.max_dom = 0;
    canvas.node_tier.forced = true;
    for &key in &keys {
        canvas.set_node_face(id(&canvas, key), Face::Derived);
    }
    let draw_at = |canvas: &mut Canvas, middle| {
        canvas.land_paused_positions(&[
            (keys[0], PortablePoint::zero()),
            (keys[1], PortablePoint::new(middle, 0.)),
            (keys[2], PortablePoint::new(100., 0.)),
        ]);
    };
    draw_at(&mut canvas, 1.);
    canvas.frame(800, 600);
    let routed = |canvas: &Canvas| {
        keys.iter()
            .copied()
            .map(|key| canvas.looks.marks(key) & marks::DIRECT != 0)
            .collect::<Vec<_>>()
    };
    assert_eq!(canvas.body_scratch.len(), 3);
    assert_eq!(
        routed(&canvas),
        [false, true, false],
        "{:?}",
        canvas.body_scratch
    );
    draw_at(&mut canvas, 50.);
    canvas.frame(800, 600);
    assert_eq!(routed(&canvas), [false; 3], "{:?}", canvas.body_scratch);
    assert_eq!(canvas.last_translation_error(), None);
}
