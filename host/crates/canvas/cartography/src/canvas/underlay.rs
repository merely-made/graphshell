use std::collections::{HashMap, HashSet};

use crate::Projection;
use crate::projection::{PositionedEdge, PositionedNode, ProjectionMetadata};
use incipit::forme::{Arrangement, GraphMemberId};
use kernel::geometry::{PortablePoint, PortableRect, PortableSize};
use kernel::graph::{Graph, NodeKey, RelationView};
use paint_list_api::DeviceIntSize;

use crate::canvas::coupling_paint::{paint_projection_with_visuals, visual_overlays};
use crate::canvas::scene_paint::{
    Camera, CanvasPaintList, ScenePaintStyle, paint_projection_filtered,
};

pub fn projection_from_graph(graph: &Graph) -> Projection {
    project(graph, |_| None, |_| true, "canvas.stored", true)
}

pub fn projection_from_positions<F>(graph: &Graph, position_of: F) -> Projection
where
    F: Fn(NodeKey) -> Option<PortablePoint>,
{
    project(graph, |k| position_of(k), |_| true, "canvas.live", false)
}

pub fn identity_arrangement(graph: &Graph) -> Arrangement {
    Arrangement::identity(graph.nodes().map(|(_, node)| node.id))
}

pub fn arrangement_of_keys(graph: &Graph, keys: &[NodeKey]) -> Arrangement {
    let set: HashSet<NodeKey> = keys.iter().copied().collect();
    Arrangement::identity(
        graph
            .nodes()
            .filter(|(k, _)| set.contains(k))
            .map(|(_, node)| node.id),
    )
}

pub fn projection_from_arrangement<F>(
    graph: &Graph,
    arrangement: &Arrangement,
    position_of: F,
) -> Projection
where
    F: Fn(NodeKey) -> Option<PortablePoint>,
{
    let keys = arrangement_keys(graph, arrangement);
    project_keys(
        graph,
        &keys,
        |k| position_of(k),
        |_| true,
        "canvas.live",
        false,
    )
}

fn arrangement_keys(graph: &Graph, arrangement: &Arrangement) -> Vec<NodeKey> {
    let members: HashSet<GraphMemberId> = arrangement.referenced_members().into_iter().collect();
    graph
        .nodes()
        .filter(|(_, node)| members.contains(&node.id))
        .map(|(key, _)| key)
        .collect()
}

fn project<F, V>(
    graph: &Graph,
    position_of: F,
    edge_visible: V,
    strategy_id: &str,
    settled: bool,
) -> Projection
where
    F: Fn(NodeKey) -> Option<PortablePoint>,
    V: Fn(&RelationView) -> bool,
{
    let keys: Vec<NodeKey> = graph.nodes().map(|(key, _node)| key).collect();
    project_keys(
        graph,
        &keys,
        position_of,
        edge_visible,
        strategy_id,
        settled,
    )
}

fn project_keys<F, V>(
    graph: &Graph,
    keys: &[NodeKey],
    position_of: F,
    edge_visible: V,
    strategy_id: &str,
    settled: bool,
) -> Projection
where
    F: Fn(NodeKey) -> Option<PortablePoint>,
    V: Fn(&RelationView) -> bool,
{
    let nodes: Vec<PositionedNode> = keys
        .iter()
        .map(|&key| PositionedNode {
            node: key,
            position: position_of(key).unwrap_or_default(),
            radius: 0.0,
        })
        .collect();
    let edges = projected_undirected_edges(graph, &edge_visible);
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

fn projected_undirected_edges(
    graph: &Graph,
    edge_visible: &impl Fn(&RelationView) -> bool,
) -> Vec<PositionedEdge> {
    let mut index_of: HashMap<(NodeKey, NodeKey), usize> = HashMap::new();
    let mut edges: Vec<PositionedEdge> = Vec::new();
    for (_, rel) in graph.projected_relations() {
        let (a, b) = (rel.from, rel.to);
        if a == b {
            continue;
        }
        if !edge_visible(&rel) {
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

pub fn canvas_paint_list_demoted<F, G, V>(
    graph: &Graph,
    position_of: F,
    is_demoted: G,
    edge_visible: V,
    viewport: DeviceIntSize,
    camera: Camera,
    style: &ScenePaintStyle,
    generation: u64,
) -> CanvasPaintList
where
    F: Fn(NodeKey) -> Option<PortablePoint>,
    G: Fn(NodeKey) -> bool,
    V: Fn(&RelationView) -> bool,
{
    let projection = project(
        graph,
        |k| position_of(k),
        edge_visible,
        "canvas.live",
        false,
    );
    let mut list =
        paint_projection_filtered(&projection, viewport, camera, style, generation, is_demoted);
    list.splice_world_overlays(visual_overlays(graph, &projection, style));
    list
}

pub fn canvas_paint_list_demoted_from_arrangement<F, G, V, R>(
    graph: &Graph,
    arrangement: &Arrangement,
    position_of: F,
    is_demoted: G,
    edge_visible: V,
    radius_of: R,
    viewport: DeviceIntSize,
    camera: Camera,
    style: &ScenePaintStyle,
    generation: u64,
) -> CanvasPaintList
where
    F: Fn(NodeKey) -> Option<PortablePoint>,
    G: Fn(NodeKey) -> bool,
    V: Fn(&RelationView) -> bool,
    R: Fn(NodeKey) -> Option<f32>,
{
    let keys = arrangement_keys(graph, arrangement);
    let mut projection = project_keys(
        graph,
        &keys,
        |k| position_of(k),
        edge_visible,
        "canvas.live",
        false,
    );
    for node in &mut projection.nodes {
        if let Some(r) = radius_of(node.node) {
            node.radius = r;
        }
    }
    let mut list =
        paint_projection_filtered(&projection, viewport, camera, style, generation, is_demoted);
    list.splice_world_overlays(visual_overlays(graph, &projection, style));
    list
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
