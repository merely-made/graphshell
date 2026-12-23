use crate::canvas::{Canvas, DerivedFacePalette, Face, GameOfLife};
use euclid::default::Point2D;
use kernel::graph::Graph;
use kernel::graph::fixtures::GraphFixtures;

fn graph_with_one_node(url: &str) -> (Graph, kernel::graph::NodeKey) {
    let mut graph = Graph::new();
    let key = graph.add_node_with_id(
        Graph::node_namespace_id(url),
        url.to_string(),
        Point2D::zero(),
    );
    (graph, key)
}

fn image_op_count(scene: &netrender::Scene) -> usize {
    scene
        .ops
        .iter()
        .filter(|op| matches!(op, netrender::SceneOp::Image(_)))
        .count()
}

fn has_shape_fill(scene: &netrender::Scene, fill: [f32; 4]) -> bool {
    scene
        .iter_shapes()
        .any(|shape| shape.fill_color == Some(fill))
}

#[test]
fn favicon_node_emits_an_image_op() {
    let (mut graph, key) = graph_with_one_node("https://ex.test/");
    let favicon = kernel::types::ImageRef::new([42u8; 32], 2, 2);
    assert!(graph.set_node_image(key, kernel::types::ImageRole::Favicon, favicon));
    let mut canvas = Canvas::with_graph(graph);
    canvas.register_resolved_image([42u8; 32], vec![255u8; 2 * 2 * 4], 2, 2);
    let (scene, _) = canvas.frame(800, 600);
    assert!(
        image_op_count(&scene) >= 1,
        "a favicon node emits at least one image op"
    );
}

#[test]
fn visible_cache_miss_requests_the_image_once() {
    let (mut graph, key) = graph_with_one_node("https://ex.test/");
    let favicon = kernel::types::ImageRef::new([42u8; 32], 2, 2);
    assert!(graph.set_node_image(key, kernel::types::ImageRole::Favicon, favicon));
    let mut canvas = Canvas::with_graph(graph);

    let (scene, _) = canvas.frame(800, 600);
    assert_eq!(
        image_op_count(&scene),
        0,
        "the cold frame has no pixels yet"
    );
    assert_eq!(canvas.take_image_requests(), vec![favicon]);

    let _ = canvas.frame(800, 600);
    assert!(
        canvas.take_image_requests().is_empty(),
        "an unresolved blob is not requested every frame"
    );
}

#[test]
fn node_without_favicon_emits_a_derived_path() {
    let (graph, _key) = graph_with_one_node("mere://note/one");
    let mut canvas = Canvas::with_graph(graph);
    canvas.set_derived_face_palette(DerivedFacePalette::new([[255, 0, 0, 255]; 8]));
    let (scene, _) = canvas.frame(800, 600);
    assert_eq!(image_op_count(&scene), 0, "no favicon -> no image op");
    assert!(
        has_shape_fill(&scene, [1.0, 0.0, 0.0, 1.0]),
        "the favicon-less node emits palette-resolved vector paths"
    );
}

#[test]
fn explicit_face_override_suppresses_the_content_default() {
    let (graph, key) = graph_with_one_node("mere://note/bare");
    let mut canvas = Canvas::with_graph(graph);
    let id = canvas.graph().get_node(key).unwrap().id;
    canvas.set_derived_face_palette(DerivedFacePalette::new([[255, 0, 0, 255]; 8]));
    canvas.set_node_face(id, Face::Bare);

    let (scene, _) = canvas.frame(800, 600);
    assert!(!has_shape_fill(&scene, [1.0, 0.0, 0.0, 1.0]));
}

#[test]
fn palette_swap_recolors_the_cached_face_without_rederiving() {
    let (graph, _key) = graph_with_one_node("mere://note/recolor");
    let mut canvas = Canvas::with_graph(graph);
    canvas.set_derived_face_palette(DerivedFacePalette::new([[255, 0, 0, 255]; 8]));
    let (red_scene, _) = canvas.frame(800, 600);
    let bytes = |canvas: &Canvas| -> Vec<_> {
        canvas
            .derived_face_cache
            .iter()
            .map(|(key, (file, _))| (key.clone(), file.clone()))
            .collect()
    };
    let cached = bytes(&canvas);

    canvas.set_derived_face_palette(DerivedFacePalette::new([[0, 0, 255, 255]; 8]));
    let (blue_scene, _) = canvas.frame(800, 600);

    assert!(has_shape_fill(&red_scene, [1.0, 0.0, 0.0, 1.0]));
    assert!(has_shape_fill(&blue_scene, [0.0, 0.0, 1.0, 1.0]));
    assert_eq!(bytes(&canvas), cached, "theme swaps keep the bytes");
}

#[test]
fn registered_sprite_scene_prop_emits_an_image_op() {
    let (graph, _key) = graph_with_one_node("https://ex.test/");
    let mut canvas = Canvas::with_graph(graph);
    canvas.register_scene_sprite("crate", vec![255u8; 4 * 4 * 4], 4, 4);
    let spec = seiche::SceneSpec {
        bodies: vec![
            seiche::SceneBodySpec::dynamic(seiche::NodeCollider::Square { half: 30.0 }, (0.0, 0.0))
                .sprite("crate"),
        ],
        gravity: (0.0, 0.0),
        default_tangible: false,
        perpetual: false,
        joints: Vec::new(),
    };
    canvas.load_scene(spec);
    let (scene, _) = canvas.frame(800, 600);
    assert!(
        image_op_count(&scene) >= 1,
        "a registered sprite prop emits an image op"
    );
}

#[test]
fn unregistered_sprite_scene_prop_emits_no_image_op() {
    let (graph, _key) = graph_with_one_node("https://ex.test/");
    let mut canvas = Canvas::with_graph(graph);
    let spec = seiche::SceneSpec {
        bodies: vec![
            seiche::SceneBodySpec::dynamic(seiche::NodeCollider::Square { half: 30.0 }, (0.0, 0.0))
                .sprite("missing"),
        ],
        gravity: (0.0, 0.0),
        default_tangible: false,
        perpetual: false,
        joints: Vec::new(),
    };
    canvas.load_scene(spec);
    let (scene, _) = canvas.frame(800, 600);
    assert_eq!(
        image_op_count(&scene),
        0,
        "an unregistered handle falls back, no image op"
    );
}

#[test]
fn game_of_life_backdrop_keeps_redrawing_until_cleared() {
    let (graph, _key) = graph_with_one_node("https://ex.test/");
    let mut canvas = Canvas::with_graph(graph);
    for _ in 0..400 {
        let _ = canvas.frame(800, 600);
    }
    let (_, settled_redraw) = canvas.frame(800, 600);
    assert!(!settled_redraw, "a settled graph with no ambient sim parks");

    canvas.set_ambient(Box::new(GameOfLife::seeded(100, 64, 0x5EED_1234)));
    let (_, with_gol) = canvas.frame(800, 600);
    assert!(with_gol, "the ambient backdrop keeps the canvas redrawing");

    canvas.clear_ambient();
    for _ in 0..400 {
        let _ = canvas.frame(800, 600);
    }
    let (_, after_clear) = canvas.frame(800, 600);
    assert!(
        !after_clear,
        "clearing the ambient backdrop lets the canvas park again"
    );
}

#[test]
fn the_identity_arrangement_is_kept_until_the_node_set_changes() {
    let (graph, _) = graph_with_one_node("https://ex.test/");
    let mut canvas = Canvas::with_graph(graph);
    canvas.resize(400, 300);
    canvas.frame(400, 300);
    let first = canvas.identity_arrangement.clone().expect("built").1;
    canvas.frame(400, 300);
    let again = canvas.identity_arrangement.clone().expect("kept").1;
    assert!(std::sync::Arc::ptr_eq(&first, &again));
    canvas.add_node_at((10.0, 10.0), "https://two.test/");
    canvas.frame(400, 300);
    let grown = canvas.identity_arrangement.clone().expect("rebuilt").1;
    assert!(!std::sync::Arc::ptr_eq(&first, &grown));
    assert_eq!(grown.referenced_members().len(), 2);
}

#[test]
fn a_kept_page_carries_a_pin_whether_or_not_it_is_selected() {
    let (graph, keys) = {
        let mut graph = kernel::graph::Graph::new();
        let keys = ["https://a.example", "https://b.example"]
            .map(|url| graph.add_node(url.to_string(), Point2D::zero()));
        (graph, keys)
    };
    let mut canvas = Canvas::with_graph(graph);
    canvas.resize(800, 600);
    for (key, x) in keys.iter().zip([-120.0, 120.0]) {
        canvas.view.set_position(*key, Point2D::new(x, 0.0));
    }
    canvas.set_physics_paused(true);
    canvas.set_graph_grammar(true);
    let [a, b] = keys.map(|key| canvas.graph().get_node(key).unwrap().id);
    let shown: std::collections::HashSet<kernel::graph::NodeKey> = keys.into_iter().collect();
    let marks = |canvas: &Canvas| canvas.pin_mark_cmds(&shown, &Default::default()).len();

    canvas.select_member(a);
    assert_eq!(marks(&canvas), 0, "selection alone draws no pin");
    canvas.set_member_foreground_pin(a, true);
    let one = marks(&canvas);
    assert!(one > 0, "pinned and selected");
    canvas.select_member(b);
    assert_eq!(marks(&canvas), one, "pinned only");
    canvas.frame(800, 600);
    assert_eq!(canvas.last_translation_error(), None);

    let hidden: std::collections::HashSet<kernel::graph::NodeKey> = [keys[1]].into_iter().collect();
    assert!(canvas.pin_mark_cmds(&hidden, &Default::default()).is_empty());

    let at = canvas.view.position_of(keys[0]).unwrap();
    let body = canvas.node_billboard(keys[0]).unwrap();
    let (head, foot) = canvas
        .pin_mark_at(keys[0], Point2D::new(at.x, at.y))
        .unwrap();
    assert!(!body.contains_screen(Point2D::new(head.x, head.y)));
    let inside = Point2D::new(foot.x + 1.0, foot.y + 1.0);
    assert!(body.contains_screen(inside), "the pin touches the page");
    canvas.set_member_foreground_pin(a, false);
    assert_eq!(marks(&canvas), 0);
}
