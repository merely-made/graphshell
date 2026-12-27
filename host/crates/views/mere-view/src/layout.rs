use std::collections::HashMap;

use cartography::adapters::{channels_read, project_graph_only};
use cartography::signals::ChannelRegistry;
use cartography::{Projection, ProjectionRequest, TargetSize, ViewIntent};
use kernel::geometry::PortablePoint;
use kernel::graph::Graph;
use kernel::graph::RelationClaim;
use kernel::graph::apply::{add_node, assert_relation};
use scenery::unit::{Disc, Leaf, UnitFrame, part_discs};
use sceno::{Size2, Vec2};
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

    let placed: HashMap<&str, Vec2> = projection
        .nodes
        .iter()
        .filter_map(|node| {
            let key = key_of.get(&node.node)?;
            Some((*key, Vec2::new(node.position.x, node.position.y)))
        })
        .collect();
    let frame = UnitFrame::enclosing(placed.values().copied(), Size2::default(), MARGIN);
    let size = Size2::new(width.max(1) as f32, height.max(1) as f32);
    let leaf = Leaf {
        inner: size,
        inset: 0.,
    };
    let mut targets: Vec<_> = graph
        .nodes
        .iter()
        .map(|node| {
            let unit = frame
                .zip(placed.get(node.key.as_str()))
                .map_or(Vec2::new(0.5, 0.5), |(frame, &at)| frame.project(at));
            Disc {
                centre: leaf.pixels(unit),
                radius: SEPARATION / 2.,
            }
        })
        .collect();
    if targets.len() <= SEPARATE_UP_TO {
        part_discs(&mut targets, size, MARGIN, 96);
    }
    graph
        .nodes
        .iter()
        .zip(targets)
        .map(|(node, disc)| {
            (
                node.key.clone(),
                (disc.centre.x / size.w, disc.centre.y / size.h),
            )
        })
        .collect()
}
