use std::collections::HashMap;

use crate::Projection;
use crate::projection::{PositionedEdge, PositionedNode, ProjectionMetadata};
use kernel::geometry::{PortablePoint, PortableRect, PortableSize};
use kernel::graph::{Graph, NodeKey};
use paint_list_api::DeviceIntSize;

use crate::canvas::coupling_paint::paint_projection_with_visuals;
use crate::canvas::scene_paint::{
    Camera, CanvasPaintList, ScenePaintStyle, paint_projection_filtered,
};

pub fn projection_from_graph(graph: &Graph) -> Projection {
    project(graph, |_| None, "canvas.stored", true)
}

pub fn projection_from_positions<F>(graph: &Graph, position_of: F) -> Projection
where
    F: Fn(NodeKey) -> Option<PortablePoint>,
{
    project(graph, position_of, "canvas.live", false)
}

fn project<F>(graph: &Graph, position_of: F, strategy_id: &str, settled: bool) -> Projection
where
    F: Fn(NodeKey) -> Option<PortablePoint>,
{
    let nodes: Vec<PositionedNode> = graph
        .nodes()
        .map(|(key, _)| PositionedNode {
            node: key,
            position: position_of(key).unwrap_or_default(),
            radius: 0.0,
        })
        .collect();
    let edges = projected_undirected_edges(graph);
    let content_bounds = bounds_of_nodes(&nodes);
    Projection {
        nodes,
        edges,
        content_bounds,
        metadata: ProjectionMetadata {
            strategy_id: Some(strategy_id.to_string()),
            settled,
            faults: Vec::new(),
            coverage: Default::default(),
        },
        ..Projection::empty()
    }
    .with_graph_coverage(graph)
}

fn projected_undirected_edges(graph: &Graph) -> Vec<PositionedEdge> {
    let mut index_of: HashMap<(NodeKey, NodeKey), usize> = HashMap::new();
    let mut edges: Vec<PositionedEdge> = Vec::new();
    for (_, rel) in graph.projected_relations() {
        let (a, b) = (rel.from, rel.to);
        if a == b {
            continue;
        }
        let pair = if a <= b { (a, b) } else { (b, a) };
        match index_of.get(&pair) {
            Some(&i) => edges[i].weight += 1.0,
            None => {
                index_of.insert(pair, edges.len());
                edges.push(PositionedEdge {
                    edge: None,
                    from: a,
                    to: b,
                    path: Vec::new(),
                    weight: 1.0,
                });
            },
        }
    }
    edges
}

pub fn canvas_paint_list(
    graph: &Graph,
    viewport: DeviceIntSize,
    camera: Camera,
    style: &ScenePaintStyle,
    generation: u64,
) -> CanvasPaintList {
    let projection = projection_from_graph(graph);
    paint_projection_with_visuals(graph, &projection, viewport, camera, style, generation)
}

pub fn canvas_paint_list_from_positions<F>(
    graph: &Graph,
    position_of: F,
    viewport: DeviceIntSize,
    camera: Camera,
    style: &ScenePaintStyle,
    generation: u64,
) -> CanvasPaintList
where
    F: Fn(NodeKey) -> Option<PortablePoint>,
{
    let projection = projection_from_positions(graph, position_of);
    paint_projection_with_visuals(graph, &projection, viewport, camera, style, generation)
}

pub fn canvas_paint_list_empty(
    viewport: DeviceIntSize,
    camera: Camera,
    style: &ScenePaintStyle,
    generation: u64,
) -> CanvasPaintList {
    paint_projection_filtered(&Projection::default(), viewport, camera, style, generation, |_| {
        false
    })
}

fn bounds_of_nodes(nodes: &[PositionedNode]) -> PortableRect {
    let mut iter = nodes.iter();
    let Some(first) = iter.next() else {
        return PortableRect::zero();
    };
    let (mut min_x, mut min_y) = (first.position.x, first.position.y);
    let (mut max_x, mut max_y) = (min_x, min_y);
    for n in iter {
        min_x = min_x.min(n.position.x);
        min_y = min_y.min(n.position.y);
        max_x = max_x.max(n.position.x);
        max_y = max_y.max(n.position.y);
    }
    PortableRect::new(
        PortablePoint::new(min_x, min_y),
        PortableSize::new(max_x - min_x, max_y - min_y),
    )
}

#[cfg(test)]
mod tests;
