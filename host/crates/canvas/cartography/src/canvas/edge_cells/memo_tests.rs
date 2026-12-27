use super::*;
use crate::canvas::Canvas;
use crate::canvas::hides::visible_relation_pairs;
use crate::canvas::tests::edits::{Dice, mixed_canvas, random_edit};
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

    canvas.hidden_links.insert(linked.key.clone());
    assert!(drawn(&canvas).len() < related.len());
}

#[test]
fn any_run_of_edits_leaves_the_links_a_full_reading_gives() {
    let mut canvas = mixed_canvas();
    let mut dice = Dice(5);
    let mut rebuilt = 0;
    for step in 0..1_000 {
        random_edit(&mut canvas, &mut dice);
        let held = canvas.held_links();
        let mut read = hold_links(visible_appearances(&canvas.graph, canvas.hides()).0);
        read.sort_by_key(|link| (link.from, link.to));
        for (read, held) in read.iter_mut().zip(held.iter()) {
            (read.forward, read.reverse) = (held.forward, held.reverse);
        }
        assert_eq!(held[..], read[..], "after edit {step}");
        let whole = HeldLinks::read(&canvas.graph, canvas.hides());
        assert_eq!(held[..], whole[..], "after edit {step}");
        let mut pulls: Vec<_> = held.topology().iter().copied().collect();
        let mut stated = visible_relation_pairs(&canvas.graph, canvas.hides());
        pulls.sort_unstable();
        stated.sort_unstable();
        assert_eq!(pulls, stated, "after edit {step}");
        rebuilt = held.revision;
        for link in held.iter() {
            assert!(held.joins(link.to, link.from));
        }
        assert!(held.pairs().is_sorted());
    }
    assert!(rebuilt > 300, "the run changed the links");
}
