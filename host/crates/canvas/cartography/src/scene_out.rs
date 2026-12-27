use std::collections::HashMap;

use kernel::graph::NodeKey;
use sceno::{
    Footprint, ProjectedItem, Region, Representation, RoutedRelation, Scene, Size2, SourceRef,
    Transform2, Vec2,
};

use crate::overlay::Overlay;
use crate::projection::Projection;

pub const MERE_GRAPH_ADAPTER: &str = "mere.graph";

pub const HEAT_CHANNEL: &str = "heat";

pub const BRIDGE_CHANNEL: &str = "bridge";

#[derive(Clone, Debug, PartialEq)]
pub struct CoveredScene {
    pub scene: Scene,
    pub coverage: mere::model::coverage::CoverageNote,
}

impl std::ops::Deref for CoveredScene {
    type Target = Scene;
    fn deref(&self) -> &Scene {
        &self.scene
    }
}

pub fn scene_from_projection(
    projection: &Projection,
    id_of: impl Fn(NodeKey) -> String,
    extent_of: impl Fn(NodeKey) -> Option<(f32, f32)>,
) -> CoveredScene {
    let mut scene = Scene::new();
    let mut instance_of: HashMap<NodeKey, sceno::InstanceId> = HashMap::new();

    let mut importance: HashMap<NodeKey, f32> = HashMap::new();
    let mut channels: HashMap<NodeKey, Vec<(String, f32)>> = HashMap::new();
    for overlay in &projection.overlays {
        match overlay {
            Overlay::ImportanceScale { node, factor } => {
                importance.insert(*node, *factor);
            },
            Overlay::ActivityHeat { node, intensity } => {
                channels
                    .entry(*node)
                    .or_default()
                    .push((HEAT_CHANNEL.to_string(), *intensity));
            },
            Overlay::BridgeEmphasis { node, weight } => {
                channels
                    .entry(*node)
                    .or_default()
                    .push((BRIDGE_CHANNEL.to_string(), *weight));
            },
            _ => {},
        }
    }

    let mut interner = sceno::SourceInterner::for_scene(&scene);
    for positioned in &projection.nodes {
        let source = interner.intern(
            &mut scene,
            SourceRef::new(MERE_GRAPH_ADAPTER, id_of(positioned.node)),
        );
        let footprint = match extent_of(positioned.node) {
            Some((w, h)) => Footprint::Rect {
                size: Size2::new(w, h),
            },
            None if positioned.radius > 0.0 => Footprint::Circle {
                radius: positioned.radius,
            },
            None => Footprint::Point,
        };
        let scale = importance.get(&positioned.node).copied().unwrap_or(1.0);
        let item = ProjectedItem {
            source,
            space: Scene::WORLD,
            transform: Transform2 {
                translate: Vec2::new(positioned.position.x, positioned.position.y),
                scale,
                rotate: 0.0,
            },
            footprint,
            representation: Representation::Glyph,
            layer: 0,
            visible: true,
            hit: None,
            channels: channels.get(&positioned.node).cloned().unwrap_or_default(),
        };
        instance_of.insert(positioned.node, sceno::InstanceId(scene.items.len() as u32));
        scene.items.push(item);
    }

    for edge in &projection.edges {
        let (Some(&from), Some(&to)) = (instance_of.get(&edge.from), instance_of.get(&edge.to))
        else {
            continue;
        };
        scene.relations.push(RoutedRelation {
            form: Default::default(),
            from,
            to,
            space: Scene::WORLD,
            points: edge.path.iter().map(|p| Vec2::new(p.x, p.y)).collect(),
            kind: None,
            weight: Some(edge.weight),
            link_key: None,
            marks: sceno::LinkMarks::default(),
            strength: None,
        });
    }

    for overlay in &projection.overlays {
        if let Overlay::ClusterHalo {
            members,
            label,
            confidence,
            ..
        } = overlay
        {
            let members: Vec<_> = members
                .iter()
                .filter_map(|n| instance_of.get(n).copied())
                .collect();
            if !members.is_empty() {
                scene.regions.push(Region {
                    members,
                    space: Scene::WORLD,
                    contour: None,
                    label: label.clone(),
                    confidence: *confidence,
                });
            }
        }
    }

    scene.bounds = sceno::Rect::new(
        Vec2::new(
            projection.content_bounds.origin.x,
            projection.content_bounds.origin.y,
        ),
        Size2::new(
            projection.content_bounds.size.width,
            projection.content_bounds.size.height,
        ),
    );
    CoveredScene {
        scene,
        coverage: projection.metadata.coverage.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projection::{PositionedEdge, PositionedNode};
    use kernel::geometry::PortablePoint;

    fn projection_two_nodes() -> Projection {
        Projection {
            nodes: vec![
                PositionedNode {
                    node: NodeKey::new(0),
                    position: PortablePoint::new(0.0, 0.0),
                    radius: 12.0,
                },
                PositionedNode {
                    node: NodeKey::new(1),
                    position: PortablePoint::new(100.0, 0.0),
                    radius: 0.0,
                },
            ],
            edges: vec![PositionedEdge {
                edge: None,
                from: NodeKey::new(0),
                to: NodeKey::new(1),
                path: vec![PortablePoint::new(0.0, 0.0), PortablePoint::new(100.0, 0.0)],
                weight: 2.0,
            }],
            ..Projection::empty()
        }
    }

    #[test]
    fn nodes_lower_to_items_with_measured_footprints() {
        let scene = scene_from_projection(
            &projection_two_nodes(),
            |k| format!("uuid:{}", k.index()),
            |k| (k.index() == 0).then_some((40.0, 40.0)),
        );
        assert_eq!(scene.items.len(), 2);
        assert_eq!(
            scene.items[0].footprint,
            Footprint::Rect {
                size: Size2::new(40.0, 40.0)
            }
        );
        assert_eq!(scene.items[1].footprint, Footprint::Point);
        assert_eq!(scene.sources[0].adapter, MERE_GRAPH_ADAPTER);
        assert_eq!(scene.sources[0].id, "uuid:0");
    }

    #[test]
    fn unmeasured_radius_falls_back_to_circle() {
        let scene =
            scene_from_projection(&projection_two_nodes(), |k| k.index().to_string(), |_| None);
        assert_eq!(scene.items[0].footprint, Footprint::Circle { radius: 12.0 });
    }

    #[test]
    fn edges_lower_to_relations_with_weight_and_path() {
        let scene =
            scene_from_projection(&projection_two_nodes(), |k| k.index().to_string(), |_| None);
        assert_eq!(scene.relations.len(), 1);
        let r = &scene.relations[0];
        assert_eq!(r.weight, Some(2.0));
        assert_eq!(r.points.len(), 2);
        assert_eq!((r.from, r.to), (sceno::InstanceId(0), sceno::InstanceId(1)));
    }

    #[test]
    fn cluster_halo_lowers_to_region() {
        let mut projection = projection_two_nodes();
        projection.overlays.push(Overlay::ClusterHalo {
            cluster_id: "c1".into(),
            members: vec![NodeKey::new(0), NodeKey::new(1)],
            label: Some("Work".into()),
            confidence: 0.8,
        });
        let scene = scene_from_projection(&projection, |k| k.index().to_string(), |_| None);
        assert_eq!(scene.regions.len(), 1);
        assert_eq!(scene.regions[0].members.len(), 2);
        assert_eq!(scene.regions[0].label.as_deref(), Some("Work"));
    }

    #[test]
    fn heat_and_bridge_lower_to_channels() {
        let mut projection = projection_two_nodes();
        projection.overlays.push(Overlay::ActivityHeat {
            node: NodeKey::new(0),
            intensity: 0.75,
        });
        projection.overlays.push(Overlay::BridgeEmphasis {
            node: NodeKey::new(0),
            weight: 0.4,
        });
        let scene = scene_from_projection(&projection, |k| k.index().to_string(), |_| None);
        let mut channels = scene.items[0].channels.clone();
        channels.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(
            channels,
            vec![
                (BRIDGE_CHANNEL.to_string(), 0.4),
                (HEAT_CHANNEL.to_string(), 0.75)
            ]
        );
    }

    #[test]
    fn an_unemphasized_node_carries_no_channels() {
        let mut projection = projection_two_nodes();
        projection.overlays.push(Overlay::ActivityHeat {
            node: NodeKey::new(0),
            intensity: 0.75,
        });
        let scene = scene_from_projection(&projection, |k| k.index().to_string(), |_| None);
        assert!(
            scene.items[1].channels.is_empty(),
            "emphasis is per node, not scene-wide"
        );
    }

    #[test]
    fn importance_scale_folds_into_transform() {
        let mut projection = projection_two_nodes();
        projection.overlays.push(Overlay::ImportanceScale {
            node: NodeKey::new(1),
            factor: 1.5,
        });
        let scene = scene_from_projection(&projection, |k| k.index().to_string(), |_| None);
        assert_eq!(scene.items[1].transform.scale, 1.5);
        assert_eq!(scene.items[0].transform.scale, 1.0);
    }
}
