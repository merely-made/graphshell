use std::collections::HashSet;

use scenograph::link::LinkKey;

use super::*;

pub(crate) fn visible_link_segments_with_assertion_hides(
    graph: &Graph,
    view: &LayoutView,
    hidden_links: &HashSet<LinkKey>,
    hidden_legacy_cells: &HashSet<EdgeCell>,
    hidden_assertions: &HashSet<String>,
    node_size: impl Fn(NodeKey) -> f32,
) -> Vec<LinkAppearanceSegment> {
    let (appearances, _) = visible_appearances(
        graph,
        Hides {
            links: hidden_links,
            cells: hidden_legacy_cells,
            assertions: hidden_assertions,
        },
    );
    place_links(
        &hold_links(appearances),
        |key| view.position_of(key),
        None,
        node_size,
    )
}

pub(crate) fn visible_link_appearances(
    graph: &Graph,
    view: &LayoutView,
    hidden_links: &HashSet<LinkKey>,
    hidden_legacy_cells: &HashSet<EdgeCell>,
    node_size: impl Fn(NodeKey) -> f32,
) -> Vec<LinkAppearanceSegment> {
    visible_link_segments_with_assertion_hides(
        graph,
        view,
        hidden_links,
        hidden_legacy_cells,
        &HashSet::new(),
        node_size,
    )
}

pub(crate) fn link_hit_test(
    graph: &Graph,
    view: &LayoutView,
    hidden_links: &HashSet<LinkKey>,
    hidden_legacy_cells: &HashSet<EdgeCell>,
    point: Point2D<f32>,
    tolerance: f32,
    node_visible: impl Fn(NodeKey) -> bool,
    node_size: impl Fn(NodeKey) -> f32,
) -> Option<LinkAppearance> {
    link_hit_test_segments(
        visible_link_appearances(graph, view, hidden_links, hidden_legacy_cells, node_size),
        point,
        tolerance,
        node_visible,
        |_| true,
    )
}

pub(crate) fn link_hit_test_segments(
    segments: Vec<LinkAppearanceSegment>,
    point: Point2D<f32>,
    tolerance: f32,
    node_visible: impl Fn(NodeKey) -> bool,
    include: impl Fn(&LinkAppearanceSegment) -> bool,
) -> Option<LinkAppearance> {
    link_hit_test_segments_mapped(segments, point, tolerance, node_visible, include, |point| {
        point
    })
}
