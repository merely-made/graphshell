use super::*;
use kernel::graph::apply::assert_relation;
use kernel::graph::fixtures::GraphFixtures;
use kernel::graph::{Graph, NodeKey, RelationClaim};
use mere::profile::core::ids;

fn row() -> (Canvas, [NodeKey; 3], [Uuid; 3]) {
    let mut graph = Graph::new();
    let keys = [
        "https://a.example",
        "https://b.example",
        "https://c.example",
    ]
    .map(|url| graph.add_node(url.to_string(), Point2D::zero()));
    for (from, to) in [(0, 1), (2, 1)] {
        let claim = RelationClaim::of(ids::REL_CITES);
        assert_relation(&mut graph, keys[from], keys[to], claim).unwrap();
    }
    let mut canvas = Canvas::with_graph(graph);
    canvas.resize(900, 600);
    canvas.recenter();
    for (key, x) in keys.iter().zip([-240.0, 0.0, 240.0]) {
        canvas.view.set_position(*key, Point2D::new(x, 0.0));
    }
    canvas.set_physics_paused(true);
    canvas.set_graph_grammar(true);
    let members = keys.map(|key| canvas.graph().get_node(key).unwrap().id);
    (canvas, keys, members)
}

fn route(members: &[Uuid]) -> Option<RouteEmphasis> {
    Some(RouteEmphasis {
        members: members.to_vec(),
    })
}

fn drawn(canvas: &mut Canvas) -> Vec<PathItem> {
    canvas.refresh_looks();
    let _ = canvas.screen_bodies((900,600), &Default::default());
    let folds = canvas.fold_projections();
    canvas
        .route_cmds(&folds, &[])
        .into_iter()
        .map(|cmd| match cmd {
            PaintCmd::DrawPath(item) => item,
            _ => panic!("a route is drawn with paths"),
        })
        .collect()
}

fn lines(items: &[PathItem]) -> usize {
    items.iter().filter(|item| item.fill.is_none()).count() / 2
}

fn heads(items: &[PathItem]) -> Vec<LayoutPoint> {
    let light = Some(rgb(palette::CAPTION_FG));
    items
        .iter()
        .filter(|item| item.fill == light && item.path.commands.len() == 4)
        .map(|item| match item.path.commands[0] {
            PathCommand::MoveTo(tip) => tip,
            _ => panic!("an arrowhead starts at its tip"),
        })
        .collect()
}

#[test]
fn a_route_draws_every_step_in_reading_order() {
    let (mut canvas, _, [a, b, c]) = row();
    assert!(drawn(&mut canvas).is_empty());
    canvas.set_route(route(&[a, b, c]));
    let there = drawn(&mut canvas);
    assert_eq!((lines(&there), heads(&there).len()), (2, 2));
    canvas.set_route(route(&[c, b, a]));
    let back = drawn(&mut canvas);
    let (right, left) = (heads(&there)[0].x, heads(&back)[1].x);
    assert!(right > left, "the same step points the other way");
    canvas.frame(900, 600);
    assert_eq!(canvas.last_translation_error(), None);
    canvas.set_route(None);
    assert!(drawn(&mut canvas).is_empty());
    canvas.set_route(route(&[]));
    assert_eq!(canvas.route(), None);
}

#[test]
fn a_route_changes_only_what_is_drawn() {
    let (mut canvas, keys, members) = row();
    canvas.select_member(members[1]);
    canvas.set_member_foreground_pin(members[2], true);
    canvas.frame(900, 600);
    let state = |canvas: &Canvas| {
        (
            canvas.selected.clone(),
            canvas.pinned_nodes.clone(),
            keys.map(|key| canvas.view.position_of(key)),
            canvas.camera.offset,
            canvas.capture_scene("Scene", "free", "test").ok(),
        )
    };
    let attention = |canvas: &Canvas| keys.map(|key| marks::attention(canvas.looks.marks(key)));
    let (before, seen) = (state(&canvas), attention(&canvas));
    canvas.set_route(route(&members));
    canvas.frame(900, 600);
    assert_eq!(state(&canvas), before);
    assert_eq!(attention(&canvas), seen);
    assert!(
        keys.iter()
            .all(|key| canvas.looks.marks(*key) & marks::ROUTE != 0)
    );
}

/// How many captions the route clears a space behind.
fn plates(canvas: &mut Canvas) -> usize {
    canvas.refresh_looks();
    let folds = canvas.fold_projections();
    let mut bodies = canvas.screen_bodies((900, 600), &Default::default());
    canvas.label_bodies(&mut bodies);
    let cmds = canvas.route_cmds(&folds, &bodies);
    cmds.iter()
        .filter(|cmd| matches!(cmd, PaintCmd::DrawRect(_)))
        .count()
}

#[test]
fn a_caption_the_route_runs_under_stays_readable() {
    let (mut canvas, keys, [a, b, c]) = row();
    canvas.set_route(route(&[a, b, c]));
    assert_eq!(
        plates(&mut canvas),
        0,
        "a level route is clear of the captions"
    );
    for (key, y) in keys.iter().zip([-200.0, 0.0, 200.0]) {
        canvas.view.set_position(*key, Point2D::new(0.0, y));
    }
    assert_eq!(plates(&mut canvas), 2, "going down it runs under two");
    canvas.set_route(None);
    assert_eq!(plates(&mut canvas), 0);
}

#[test]
fn a_page_in_a_fold_lights_the_fold() {
    let (mut canvas, keys, [a, b, c]) = row();
    canvas.select_member(b);
    canvas.toggle_select_member(c);
    canvas.fold_selected("test").unwrap();
    assert!(canvas.fold_hides(keys[1]) && canvas.fold_hides(keys[2]));
    canvas.set_route(route(&[a, b, c]));
    let items = drawn(&mut canvas);
    assert_eq!(lines(&items), 1, "the step inside the fold has no line");
    assert!(canvas.route_members_off_map().is_empty());
}

#[test]
fn a_page_off_this_map_is_named_and_skipped() {
    let (mut canvas, _, [a, b, c]) = row();
    canvas.scope_to_exact_members([a, b]);
    canvas.set_route(route(&[a, b, c]));
    assert_eq!(canvas.route_members_off_map(), [c]);
    assert_eq!(lines(&drawn(&mut canvas)), 1);
    let gone = Uuid::from_u128(5);
    canvas.set_route(route(&[a, gone]));
    assert_eq!(canvas.route_members_off_map(), [gone]);
    assert_eq!(lines(&drawn(&mut canvas)), 0);
}

#[test]
fn fitting_a_route_brings_its_pages_into_view() {
    let (mut canvas, keys, members) = row();
    assert!(!canvas.fit_route());
    canvas.camera.offset = (-9_000.0, 4_000.0);
    canvas.set_route(route(&members));
    assert!(canvas.fit_route());
    for key in keys {
        let at = canvas.view.position_of(key).unwrap();
        let (x, y) = canvas.camera.to_screen(PortablePoint::new(at.x, at.y));
        assert!((0.0..900.0).contains(&x) && (0.0..600.0).contains(&y));
    }
}

#[test]
fn the_page_selected_first_leads_the_selection() {
    let (mut canvas, _, [a, b, c]) = row();
    canvas.select_member(c);
    canvas.toggle_select_member(a);
    assert_eq!(canvas.selected_members(), [c, a]);
    canvas.toggle_select_member(b);
    assert_eq!(canvas.selected_members()[0], c);
    let held = canvas.selected_members();
    canvas.set_selected_members(&[]);
    canvas.set_selected_members(&held);
    assert_eq!(canvas.selected_members()[0], c);
    canvas.set_selected_members(&[b, a]);
    assert_eq!(canvas.selected_members(), [b, a]);
}
