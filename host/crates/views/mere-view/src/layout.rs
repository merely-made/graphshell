use std::collections::HashMap;

use cartography::adapters::{channels_read, project_graph_only};
use cartography::signals::ChannelRegistry;
use cartography::{Projection, ProjectionRequest, TargetSize, ViewIntent};
use kernel::geometry::PortablePoint;
use kernel::graph::Graph;
use kernel::graph::RelationClaim;
use kernel::graph::apply::{add_node, assert_relation};
use uuid::Uuid;

use crate::model::GraphModel;

pub const DEFAULT_LAYOUT: &str = "spectral.default";

const MARGIN: f32 = 0.08;

pub const SEPARATION: f32 = 44.0;

const SEPARATE_UP_TO: usize = 2000;

pub fn lay_out(
    graph: &GraphModel,
    layout: &str,
    width: u32,
    height: u32,
) -> HashMap<String, (f32, f32)> {
    let mut scratch = Graph::new();
    let mut key_of = HashMap::with_capacity(graph.nodes.len());
    let mut node_of = HashMap::with_capacity(graph.nodes.len());
    for (index, node) in graph.nodes.iter().enumerate() {
        let id = Uuid::from_u128(index as u128 + 1);
        let at = add_node(
            &mut scratch,
            Some(id),
            format!("mere-view:node/{index}"),
            PortablePoint::new(0.0, 0.0),
        );
        key_of.insert(at, node.key.as_str());
        node_of.insert(node.key.as_str(), at);
    }
    for relation in &graph.relations {
        let (Some(&from), Some(&to)) = (
            node_of.get(relation.from.as_str()),
            node_of.get(relation.to.as_str()),
        ) else {
            continue;
        };
        let link = RelationClaim::of(mere::profile::core::ids::REL_HYPERLINK);
        assert_relation(&mut scratch, from, to, link);
    }

    let mut registry = ChannelRegistry::new();
    let mut channels: Vec<&str> = channels_read(layout).to_vec();
    channels.extend(channels_read(DEFAULT_LAYOUT));
    let signals = registry.disclose(&scratch, &channels, None);
    let request = ProjectionRequest {
        graph: &scratch,
        signals: &signals,
        intent: ViewIntent {
            target_size: TargetSize::Pixels {
                width: width.max(1),
                height: height.max(1),
            },
            ..ViewIntent::default()
        },
    };
    let projection = project_graph_only(layout, &request)
        .or_else(|| project_graph_only(DEFAULT_LAYOUT, &request))
        .unwrap_or_else(Projection::empty);

    let placed: HashMap<&str, (f32, f32)> = projection
        .nodes
        .iter()
        .filter_map(|node| {
            let key = key_of.get(&node.node)?;
            Some((*key, (node.position.x, node.position.y)))
        })
        .collect();
    let span = |axis: fn(&(f32, f32)) -> f32| {
        placed
            .values()
            .map(axis)
            .fold(None, |range, value| match range {
                None => Some((value, value)),
                Some((low, high)) => Some((f32::min(low, value), f32::max(high, value))),
            })
    };
    let fit = |value: f32, range: Option<(f32, f32)>| match range {
        Some((low, high)) if high - low > f32::EPSILON => {
            MARGIN + (value - low) / (high - low) * (1.0 - 2.0 * MARGIN)
        },
        _ => 0.5,
    };
    let (xs, ys) = (span(|at| at.0), span(|at| at.1));
    let (width, height) = (width.max(1) as f32, height.max(1) as f32);
    let mut points: Vec<(f32, f32)> = graph
        .nodes
        .iter()
        .map(|node| {
            let (x, y) = placed
                .get(node.key.as_str())
                .map_or((0.5, 0.5), |&(x, y)| (fit(x, xs), fit(y, ys)));
            (x * width, y * height)
        })
        .collect();
    separate(&mut points, width, height);
    graph
        .nodes
        .iter()
        .zip(points)
        .map(|(node, (x, y))| (node.key.clone(), (x / width, y / height)))
        .collect()
}

fn separate(points: &mut [(f32, f32)], width: f32, height: f32) {
    if points.len() > SEPARATE_UP_TO {
        return;
    }
    const GOLDEN_ANGLE: f32 = 2.399_963;
    let (left, right) = (width * MARGIN, (width * (1.0 - MARGIN)).max(width * MARGIN));
    let (top, bottom) = (
        height * MARGIN,
        (height * (1.0 - MARGIN)).max(height * MARGIN),
    );
    let inside = |point: &mut (f32, f32)| {
        point.0 = point.0.clamp(left, right);
        point.1 = point.1.clamp(top, bottom);
    };
    for _ in 0..96 {
        let mut moved = false;
        for i in 0..points.len() {
            for j in (i + 1)..points.len() {
                let (dx, dy) = (points[j].0 - points[i].0, points[j].1 - points[i].1);
                let distance = (dx * dx + dy * dy).sqrt();
                if distance >= SEPARATION {
                    continue;
                }
                let (ux, uy) = if distance > 0.01 {
                    (dx / distance, dy / distance)
                } else {
                    let angle = j as f32 * GOLDEN_ANGLE;
                    (angle.cos(), angle.sin())
                };
                let push = (SEPARATION - distance) / 2.0 + 0.25;
                points[i].0 -= ux * push;
                points[i].1 -= uy * push;
                points[j].0 += ux * push;
                points[j].1 += uy * push;
                inside(&mut points[i]);
                inside(&mut points[j]);
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    for point in points {
        inside(point);
    }
}
