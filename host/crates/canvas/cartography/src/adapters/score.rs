use std::collections::HashMap;

use kernel::graph::NodeKey;
use sceno::{Arrangement, Footprint, Representation, Score, ScoreItem, Size2, SourceRef, Vec2};

use crate::projection::{PositionedEdge, PositionedNode, Projection, ProjectionMetadata};
use crate::request::{AxisValue, ProjectionRequest};
use crate::scene_out::MERE_GRAPH_ADAPTER;
use crate::signals::{ORDER_TIMELINE, SignalFault};
use kernel::geometry::{PortablePoint, PortableRect, PortableSize};

#[derive(Default)]
pub struct Disclosures {
    pub axis: Option<HashMap<NodeKey, AxisValue>>,
    pub embedding: Option<HashMap<NodeKey, Vec2>>,
    pub weight: Option<HashMap<NodeKey, f32>>,
}

impl Disclosures {
    pub fn from_intent(request: &ProjectionRequest<'_>) -> Self {
        Self {
            axis: request.intent.axis_values.clone(),
            ..Self::default()
        }
    }

    pub fn with_axis(mut self, axis: HashMap<NodeKey, AxisValue>) -> Self {
        self.axis = Some(axis);
        self
    }

    pub fn with_embedding(mut self, embedding: HashMap<NodeKey, Vec2>) -> Self {
        self.embedding = Some(embedding);
        self
    }

    pub fn with_weight(mut self, weight: HashMap<NodeKey, f32>) -> Self {
        self.weight = Some(weight);
        self
    }
}

fn axis_to_sceno(value: &AxisValue) -> sceno::AxisValue {
    match value {
        AxisValue::Numeric(at) => sceno::AxisValue::Numeric(*at),
        AxisValue::Categorical(tag) => sceno::AxisValue::Categorical(tag.clone()),
    }
}

pub fn score_from_request(
    request: &ProjectionRequest<'_>,
    arrangement: Arrangement,
    disclosures: &Disclosures,
) -> Result<(Score, Vec<NodeKey>), SignalFault> {
    let order = request.signals.order(ORDER_TIMELINE)?;
    let mut score = Score::new(arrangement);
    let mut keys = Vec::new();

    let nodes = order
        .order
        .iter()
        .filter_map(|key| Some((*key, request.graph.get_node(*key)?)));
    for (ordinal, (key, node)) in nodes.enumerate() {
        let (width, height) = request
            .intent
            .extents
            .as_ref()
            .and_then(|extents| extents.get(&key))
            .copied()
            .unwrap_or((0.0, 0.0));
        score.items.push(ScoreItem {
            source: SourceRef::new(MERE_GRAPH_ADAPTER, node.id.to_string()),
            ordinal: ordinal as u32,
            footprint: if width > 0.0 && height > 0.0 {
                Footprint::Rect {
                    size: Size2::new(width, height),
                }
            } else {
                Footprint::Point
            },
            representation: Representation::Glyph,
            placement: sceno::Placement::Ordinal,
            layer: 0,
            visible: true,
            axis: disclosures
                .axis
                .as_ref()
                .and_then(|axis| axis.get(&key))
                .map(axis_to_sceno),
            embedding: disclosures
                .embedding
                .as_ref()
                .and_then(|embedding| embedding.get(&key))
                .copied(),
            weight: disclosures
                .weight
                .as_ref()
                .and_then(|weight| weight.get(&key))
                .copied(),
        });
        keys.push(key);
    }

    Ok((score, keys))
}

pub fn project_arrangement(
    strategy_id: &str,
    request: &ProjectionRequest<'_>,
    arrangement: Arrangement,
    disclosures: &Disclosures,
    mut faults: Vec<SignalFault>,
) -> Projection {
    let scored = score_from_request(request, arrangement, disclosures);
    if let Err(fault) = &scored {
        faults.push(fault.clone());
    }
    if !faults.is_empty() {
        return faulted_projection(strategy_id, faults).with_graph_coverage(request.graph);
    }
    let (score, keys) = scored.expect("no fault above");
    if keys.is_empty() {
        return empty_projection(strategy_id).with_graph_coverage(request.graph);
    }
    project_score(strategy_id, request, &score, &keys)
}

pub fn project_score(
    strategy_id: &str,
    request: &ProjectionRequest<'_>,
    score: &Score,
    keys: &[NodeKey],
) -> Projection {
    let scene = scenomise::solve(score);
    let positions: HashMap<NodeKey, PortablePoint> = scene
        .items
        .iter()
        .zip(keys)
        .map(|(item, key)| {
            (
                *key,
                PortablePoint::new(item.transform.translate.x, item.transform.translate.y),
            )
        })
        .collect();
    let mut projection = projection_from_positions(strategy_id, request, positions);
    projection.regions = scene
        .regions
        .iter()
        .filter_map(|region| {
            let Some(sceno::Footprint::Polygon { points }) = &region.contour else {
                return None;
            };
            Some(crate::projection::ProjectedRegion {
                contour: points.iter().map(|p| PortablePoint::new(p.x, p.y)).collect(),
                label: region.label.clone(),
                members: region
                    .members
                    .iter()
                    .filter_map(|instance| keys.get(instance.0 as usize).copied())
                    .collect(),
            })
        })
        .collect();
    projection
}

pub fn faulted_projection(strategy_id: &str, faults: Vec<SignalFault>) -> Projection {
    let mut projection = empty_projection(strategy_id);
    projection.metadata.faults = faults;
    projection
}

pub fn empty_projection(strategy_id: &str) -> Projection {
    Projection {
        metadata: ProjectionMetadata {
            strategy_id: Some(strategy_id.to_string()),
            settled: true,
            faults: Vec::new(),
            coverage: Default::default(),
        },
        ..Projection::empty()
    }
}

pub fn projection_from_positions(
    strategy_id: &str,
    request: &ProjectionRequest<'_>,
    positions: HashMap<NodeKey, PortablePoint>,
) -> Projection {
    let nodes: Vec<PositionedNode> = positions
        .iter()
        .map(|(key, position)| PositionedNode {
            node: *key,
            position: *position,
            radius: 0.0,
        })
        .collect();
    let edges = build_positioned_edges(request, &positions);
    Projection {
        nodes,
        edges,
        overlays: Vec::new(),
        minimap: None,
        content_bounds: bounds_of(&positions),
        metadata: ProjectionMetadata {
            strategy_id: Some(strategy_id.to_string()),
            settled: true,
            faults: Vec::new(),
            coverage: Default::default(),
        },
        regions: Vec::new(),
    }
    .with_graph_coverage(request.graph)
}

pub fn build_positioned_edges(
    request: &ProjectionRequest<'_>,
    positions: &HashMap<NodeKey, PortablePoint>,
) -> Vec<PositionedEdge> {
    request
        .graph
        .projected_relations()
        .filter(|(_, view)| view.from != view.to)
        .map(|(_, view)| PositionedEdge {
            edge: None,
            from: view.from,
            to: view.to,
            path: vec![
                positions.get(&view.from).copied().unwrap_or_default(),
                positions.get(&view.to).copied().unwrap_or_default(),
            ],
            weight: 1.0,
        })
        .collect()
}

pub fn bounds_of(positions: &HashMap<NodeKey, PortablePoint>) -> PortableRect {
    let mut values = positions.values();
    let Some(first) = values.next() else {
        return PortableRect::zero();
    };
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (first.x, first.y, first.x, first.y);
    for position in values {
        min_x = min_x.min(position.x);
        min_y = min_y.min(position.y);
        max_x = max_x.max(position.x);
        max_y = max_y.max(position.y);
    }
    PortableRect::new(
        PortablePoint::new(min_x, min_y),
        PortableSize::new((max_x - min_x).max(0.0), (max_y - min_y).max(0.0)),
    )
}
