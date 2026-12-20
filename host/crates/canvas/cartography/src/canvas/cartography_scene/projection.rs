use super::*;

#[allow(clippy::too_many_arguments)]
pub(super) fn project_canvas_dispatch(
    registry: &mut ChannelRegistry,
    id: &str,
    graph: &Graph,
    focus: Option<NodeKey>,
    width: u32,
    height: u32,
    clusters: Option<&crate::ClusterSet>,
    extents: Option<&HashMap<NodeKey, (f32, f32)>>,
    recent_first: bool,
) -> crate::Projection {
    use crate::adapters::{KanbanAdapter, RadialAdapter, TimelineAdapter, channels_read};
    let mut options = CartographySceneOptions::canvas_pixels(width, height);
    options.extents = extents.cloned();
    if id == "phyllotaxis.default" {
        return spiral_in(registry, graph, extents, focus, recent_first, 1.0, None).projection;
    }
    if id == super::super::mosaic::MOSAIC_ARRANGEMENT {
        let state = super::super::mosaic::MosaicState::default();
        return super::super::mosaic::project_mosaic(
            registry, graph, &state, width, height, extents,
        );
    }
    let mut provenance_columns = Vec::new();
    let axis: Option<HashMap<NodeKey, AxisValue>> = match id {
        "kanban.default" | "partition.default" => Some(
            registry
                .sites(graph)
                .iter()
                .map(|(key, site)| (*key, AxisValue::Categorical(site.clone())))
                .collect(),
        ),
        "kanban.community" => {
            let clusters = match clusters {
                Some(handed) => handed,
                None => registry.community(graph),
            };
            let mut axis: HashMap<NodeKey, AxisValue> = HashMap::new();
            for (i, cluster) in clusters.clusters.iter().enumerate() {
                let label = cluster
                    .label
                    .clone()
                    .unwrap_or_else(|| format!("Cluster {}", i + 1));
                for &member in &cluster.members {
                    axis.insert(member, AxisValue::Categorical(label.clone()));
                }
            }
            Some(axis)
        },
        "timeline.default" => Some(
            registry
                .enumeration(graph)
                .iter()
                .enumerate()
                .map(|(i, key)| (*key, AxisValue::Numeric(i as f64)))
                .collect(),
        ),
        "sets.default" => {
            options.focus = focus;
            Some(super::super::scene_axes::tag_sets(graph))
        },
        "provenance.default" => {
            let (axis, order) = super::super::scene_axes::derivation_columns(graph);
            provenance_columns = order;
            Some(axis)
        },
        "radial.default" => {
            let Some(focus) = focus else {
                return crate::Projection::unavailable(graph, "projection focus unavailable");
            };
            options.focus = Some(focus);
            None
        },
        _ => None,
    };
    let signals = registry.disclose(graph, channels_read(id), focus);
    let mut intent = options.to_view_intent();
    intent.axis_values = axis;
    let request = ProjectionRequest {
        graph,
        signals: &signals,
        intent,
    };
    match id {
        "kanban.default" | "kanban.community" => KanbanAdapter::default().project(&request),
        "timeline.default" => TimelineAdapter::default().project(&request),
        "radial.default" => RadialAdapter::default().project(&request),
        "partition.default" => crate::adapters::PartitionAdapter::default().project(&request),
        "sets.default" => crate::adapters::SetsAdapter::default().project(&request),
        "provenance.default" => KanbanAdapter {
            config: sceno::Kanban {
                column_order: provenance_columns,
                ..sceno::Kanban::default()
            },
        }
        .project(&request),
        other => crate::adapters::project_graph_only(other, &request).unwrap_or_else(|| {
            crate::Projection::unavailable(graph, "projection strategy unavailable")
        }),
    }
}

pub fn signal_overlays(
    clusters: Option<&crate::ClusterSet>,
    bridges: Option<&crate::BridgeNodes>,
) -> Vec<crate::Overlay> {
    use crate::Overlay;
    let mut overlays = Vec::new();
    if let Some(set) = clusters {
        for cluster in &set.clusters {
            overlays.push(Overlay::ClusterHalo {
                cluster_id: cluster.id.clone(),
                members: cluster.members.clone(),
                label: cluster.label.clone(),
                confidence: cluster.confidence,
            });
        }
    }
    if let Some(b) = bridges {
        for &node in &b.bridges {
            overlays.push(Overlay::BridgeEmphasis { node, weight: 1.0 });
        }
    }
    overlays
}

pub fn project_canvas_subgraph(
    graph: &Graph,
    scope: &[NodeKey],
    id: &str,
    focus: Option<NodeKey>,
    width: u32,
    height: u32,
) -> Vec<(NodeKey, PortablePoint)> {
    let scope_set: HashSet<NodeKey> = scope.iter().copied().collect();
    let mut sub = Graph::new();
    for &key in scope {
        if let Some(node) = graph.get_node(key) {
            let _ = kernel::graph::apply::add_node(
                &mut sub,
                Some(node.id),
                node.url().to_string(),
                PortablePoint::zero(),
            );
        }
    }
    let mut seen: HashSet<(NodeKey, NodeKey)> = HashSet::new();
    for (_, r) in graph.projected_relations() {
        if r.from == r.to || !scope_set.contains(&r.from) || !scope_set.contains(&r.to) {
            continue;
        }
        let pair = if r.from <= r.to {
            (r.from, r.to)
        } else {
            (r.to, r.from)
        };
        if !seen.insert(pair) {
            continue;
        }
        let (Some(fa), Some(fb)) = (graph.get_node(r.from), graph.get_node(r.to)) else {
            continue;
        };
        let (Some(sa), Some(sb)) = (sub.get_node_key_by_id(fa.id), sub.get_node_key_by_id(fb.id))
        else {
            continue;
        };
        let _ = kernel::graph::apply::assert_relation(
            &mut sub,
            sa,
            sb,
            RelationClaim::of(mere::profile::core::ids::REL_USER_GROUPED),
        );
    }
    let sub_focus = focus
        .and_then(|f| graph.get_node(f))
        .and_then(|n| sub.get_node_key_by_id(n.id));
    project_canvas_strategy(
        &mut ChannelRegistry::new(),
        id,
        &sub,
        sub_focus,
        width,
        height,
        None,
        None,
        false,
    )
    .into_iter()
    .filter_map(|(sub_key, pos)| {
        let nid = sub.get_node(sub_key)?.id;
        let main_key = graph.get_node_key_by_id(nid)?;
        Some((main_key, pos))
    })
    .collect()
}
