use super::*;
use crate::canvas::Canvas;
use kernel::graph::fixtures::GraphFixtures;

fn drawn(canvas: &Canvas) -> Vec<String> {
    let fresh = visible_link_segments_with_assertion_hides(
        &canvas.graph,
        &canvas.view,
        &canvas.hidden_links,
        &canvas.hidden_edges,
        &canvas.hidden_assertions,
        |key| canvas.node_size(key),
    );
    let kept = canvas.rendered_link_segments();
    let ends = |segments: &[LinkAppearanceSegment]| {
        segments
            .iter()
            .map(|s| format!("{:?} {:?} {:?}", s.appearance, s.from, s.to))
            .collect::<Vec<_>>()
    };
    assert_eq!(ends(&kept), ends(&fresh));
    ends(&kept)
}

#[test]
fn remembered_links_follow_positions_relations_and_hides() {
    let mut canvas = Canvas::with_sample_graph();
    let first = drawn(&canvas);
    assert!(!first.is_empty());

    let nodes: Vec<_> = canvas.graph.nodes().map(|(key, _)| key).collect();
    let linked = canvas.rendered_link_segments()[0].appearance.clone();
    canvas
        .view
        .set_position(linked.display_from, Point2D::new(901.0, -77.0));
    let moved = drawn(&canvas);
    assert_eq!(moved.len(), first.len());
    assert_ne!(moved, first);

    canvas
        .graph
        .assert_semantic_predicate(nodes[0], nodes[nodes.len() - 1], "remembers".into());
    let related = drawn(&canvas);
    assert_ne!(related, moved);

    canvas.hidden_links.insert(linked.key);
    assert!(drawn(&canvas).len() < related.len());
}
