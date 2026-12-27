use std::collections::HashMap;

use euclid::default::Point2D;
use kernel::geometry::PortablePoint;
use kernel::graph::fixtures::GraphFixtures;
use kernel::graph::{Graph, NodeKey};
use scenograph::attention::Attention;
use scenograph::suggestion::{SuggestionMark, SuggestionSettings};

use super::marks;
use crate::canvas::build::hyperlink;
use crate::canvas::node_billboard::Projector;
use crate::canvas::{Canvas, NodeShape, NodeState};

const SHAPES: [NodeShape; 5] = [
    NodeShape::Square,
    NodeShape::RoundedSquare,
    NodeShape::Circle,
    NodeShape::Diamond,
    NodeShape::Hexagon,
];

fn canvas_of(count: usize) -> (Canvas, Vec<NodeKey>) {
    let mut graph = Graph::new();
    let keys: Vec<_> = (0..count)
        .map(|i| {
            graph.add_node(
                format!("https://{}.example/{i}", i % 3),
                PortablePoint::zero(),
            )
        })
        .collect();
    for pair in keys.windows(2) {
        graph.assert_relation(pair[0], pair[1], hyperlink());
    }
    let mut canvas = Canvas::with_graph(graph);
    canvas.resize(800, 600);
    canvas.set_physics_paused(true);
    for (index, key) in keys.iter().enumerate() {
        let at = Point2D::new((index % 5) as f32 * 90.0, (index / 5) as f32 * 90.0);
        canvas.view.set_position(*key, at);
    }
    (canvas, keys)
}

fn id(canvas: &Canvas, key: NodeKey) -> uuid::Uuid {
    canvas.graph().get_node(key).unwrap().id
}

fn dress(canvas: &mut Canvas, keys: &[NodeKey]) {
    let shapes = keys
        .iter()
        .zip(SHAPES.iter().cycle())
        .map(|(key, shape)| (id(canvas, *key), *shape))
        .collect();
    canvas.set_node_shapes(shapes);
    let states = [NodeState::Open, NodeState::Closed, NodeState::Idle];
    let states = keys
        .iter()
        .zip(states.iter().cycle())
        .map(|(key, state)| (id(canvas, *key), *state))
        .collect();
    canvas.set_node_states(states);
    canvas.set_node_size(id(canvas, keys[1]), 80.0);
    canvas.set_suggestion_settings(SuggestionSettings {
        on: true,
        mark: SuggestionMark::Ring,
        ..SuggestionSettings::default()
    });
    canvas.set_suggested_members([id(canvas, keys[4])]);
    canvas.select_member(id(canvas, keys[2]));
    canvas.select_member(id(canvas, keys[3]));
    canvas.set_member_foreground_pin(id(canvas, keys[6]), true);
}

#[test]
fn every_row_places_the_body_the_single_page_lookup_places() {
    for grammar in [false, true] {
        let (mut canvas, keys) = canvas_of(12);
        dress(&mut canvas, &keys);
        canvas.set_graph_grammar(grammar);
        canvas.size_by_degree = true;
        canvas.height_by_degree = true;
        canvas.camera.yaw = 0.4;
        canvas.camera.tilt = 0.7;
        canvas.refresh_looks();
        let projector = Projector::new(canvas.camera).unwrap();
        for &key in &keys {
            let look = canvas.looks.look(key).unwrap();
            let attention = marks::attention(canvas.looks.marks(key));
            assert_eq!(attention, canvas.attention_of_key(key), "{key:?}");
            let at = canvas.places.get(key).unwrap();
            let placed = projector.place(
                PortablePoint::new(at.x, at.y),
                look.solid(grammar, attention),
            );
            assert!(placed.is_some());
            assert_eq!(placed, canvas.node_billboard(key), "{grammar} {key:?}");
        }
    }
}

#[test]
fn a_still_or_panned_frame_keeps_the_table_and_a_new_look_rebuilds_it() {
    let (mut canvas, keys) = canvas_of(8);
    dress(&mut canvas, &keys);
    canvas.frame(800, 600);
    let builds = canvas.looks.builds();
    canvas.frame(800, 600);
    canvas.camera.offset.0 += 40.0;
    canvas.select_only(keys[0]);
    canvas.frame(800, 600);
    assert_eq!(canvas.looks.builds(), builds);
    assert_eq!(canvas.looks.marks(keys[2]) & marks::SELECTED, 0);
    assert_ne!(canvas.looks.marks(keys[0]) & marks::SELECTED, 0);

    let same: HashMap<_, _> = canvas
        .node_states
        .iter()
        .map(|(key, state)| (id(&canvas, *key), *state))
        .collect();
    canvas.set_node_states(same);
    canvas.frame(800, 600);
    assert_eq!(canvas.looks.builds(), builds, "the same states change nothing");

    canvas.set_node_states(HashMap::from([(id(&canvas, keys[5]), NodeState::Open)]));
    canvas.frame(800, 600);
    assert_eq!(canvas.looks.builds(), builds + 1);
    canvas.set_node_size(id(&canvas, keys[5]), 60.0);
    canvas.frame(800, 600);
    assert_eq!(canvas.looks.builds(), builds + 2);
    assert_eq!(canvas.looks.look(keys[5]).unwrap().side, 60.0);
}

#[test]
fn a_removed_page_leaves_no_row_position_or_mark() {
    let (mut canvas, keys) = canvas_of(6);
    canvas.select_only(keys[5]);
    canvas.frame(800, 600);
    canvas.graph.remove_node(keys[5]);
    canvas.reconcile_derived();
    canvas.frame(800, 600);
    assert!(canvas.looks.look(keys[5]).is_none());
    assert!(canvas.places.get(keys[5]).is_none());
    assert_eq!(canvas.looks.marks(keys[5]), 0);
    assert!(!canvas.gnode_of.contains_key(&keys[5]));
}

#[test]
fn attention_reads_the_strongest_mark_first() {
    assert_eq!(marks::attention(0), Attention::Ambient);
    assert_eq!(marks::attention(marks::SUGGESTED), Attention::Suggestion);
    let kept_back = marks::SUGGESTED | marks::RETAINED;
    assert_eq!(marks::attention(kept_back), Attention::Retained);
    assert_eq!(
        marks::attention(kept_back | marks::SELECTED),
        Attention::Forward
    );
    assert_eq!(marks::attention(marks::PINNED), Attention::Ambient);
}
