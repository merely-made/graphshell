use std::collections::HashMap;

use crate::Projection;
use kernel::geometry::PortablePoint;
use kernel::graph::{COUPLING_VOCAB, FieldDefinition, Graph, NodeKey};
use numen::{FieldRegistry, eval_scalar};
use paint_list_api::{
    ColorF, CommonPlacement, DeviceIntSize, LayoutPoint, LayoutRect, PaintCmd, RectItem,
};

use crate::canvas::scene_paint::{Camera, CanvasPaintList, ScenePaintStyle, paint_projection};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecognizedVisual {
    Halo,
    Tint,
}

impl RecognizedVisual {
    pub fn from_predicate(predicate: &str) -> Option<Self> {
        match predicate.strip_prefix(COUPLING_VOCAB)? {
            "visual/halo" => Some(Self::Halo),
            "visual/tint" => Some(Self::Tint),
            _ => None,
        }
    }
}

pub fn visual_overlays(
    graph: &Graph,
    projection: &Projection,
    style: &ScenePaintStyle,
) -> Vec<PaintCmd> {
    let placed: HashMap<NodeKey, (PortablePoint, f32)> = projection
        .nodes
        .iter()
        .map(|n| {
            let r = if n.radius > 0.0 {
                n.radius
            } else {
                style.default_node_radius
            };
            (n.node, (n.position, r))
        })
        .collect();

    let mut registry = FieldRegistry::new();
    for f in graph.fields() {
        registry.insert_with_id(f.id, f.definition.clone());
    }

    let mut cmds = Vec::new();
    for coupling in graph.couplings() {
        let Some(visual) = coupling
            .response
            .predicate()
            .and_then(RecognizedVisual::from_predicate)
        else {
            continue;
        };
        let Some(field) = graph.field(coupling.field) else {
            continue;
        };
        let FieldDefinition::Scalar(scalar) = &field.definition else {
            continue;
        };
        for node in graph.nodes_matching(&coupling.selector) {
            let Some(&(pos, radius)) = placed.get(&node) else {
                continue;
            };
            let value = eval_scalar(scalar, &registry, pos.x, pos.y, 0.0);
            let intensity = (value * coupling.strength).clamp(0.0, 1.0);
            if intensity <= f32::EPSILON {
                continue;
            }
            cmds.push(overlay_rect(visual, pos, radius, intensity, style));
        }
    }
    cmds
}

fn overlay_rect(
    visual: RecognizedVisual,
    center: PortablePoint,
    radius: f32,
    intensity: f32,
    style: &ScenePaintStyle,
) -> PaintCmd {
    let (extent, color) = match visual {
        RecognizedVisual::Halo => (
            radius * (1.0 + intensity),
            ColorF::new(1.0, 0.93, 0.6, 0.6 * intensity),
        ),
        RecognizedVisual::Tint => (
            radius,
            ColorF::new(
                style.node_color.r,
                style.node_color.g,
                style.node_color.b,
                intensity,
            ),
        ),
    };
    let bounds = LayoutRect::new(
        LayoutPoint::new(center.x - extent, center.y - extent),
        LayoutPoint::new(center.x + extent, center.y + extent),
    );
    PaintCmd::DrawRect(RectItem {
        placement: CommonPlacement::new(bounds),
        color,
    })
}

pub fn paint_projection_with_visuals(
    graph: &Graph,
    projection: &Projection,
    viewport: DeviceIntSize,
    camera: Camera,
    style: &ScenePaintStyle,
    generation: u64,
) -> CanvasPaintList {
    let mut list = paint_projection(projection, viewport, camera, style, generation);
    list.splice_world_overlays(visual_overlays(graph, projection, style));
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projection::PositionedNode;
    use kernel::graph::fixtures::GraphFixtures;
    use kernel::graph::{
        Coupling, CouplingId, CouplingResponse, Field, FieldDefinition, FieldId, NodeSelector,
        ScalarField,
    };
    use uuid::Uuid;

    fn halo_iri() -> String {
        format!("{COUPLING_VOCAB}visual/halo")
    }

    fn graph_field_and_projection(response: CouplingResponse) -> (Graph, Projection) {
        let mut g = Graph::new();
        let node = g.add_node_with_id(
            Uuid::from_u128(1),
            "mere://a".into(),
            PortablePoint::new(0.0, 0.0),
        );
        let fid = FieldId::from_uuid(Uuid::from_u128(0xF1));
        g.add_field(Field::new(
            fid,
            FieldDefinition::Scalar(ScalarField::gaussian_at(0.0, 0.0, 50.0)),
        ));
        g.add_coupling(Coupling::new(
            CouplingId::from_uuid(Uuid::from_u128(1)),
            fid,
            NodeSelector::All,
            response,
            1.0,
        ));
        let projection = Projection {
            nodes: vec![PositionedNode {
                node,
                position: PortablePoint::new(0.0, 0.0),
                radius: 10.0,
            }],
            ..Projection::empty()
        };
        (g, projection)
    }

    fn rect_alpha(cmd: &PaintCmd) -> f32 {
        match cmd {
            PaintCmd::DrawRect(r) => r.color.a,
            other => panic!("expected DrawRect, got {other:?}"),
        }
    }

    #[test]
    fn recognized_visual_emits_overlay_scaled_by_field() {
        let (g, projection) = graph_field_and_projection(CouplingResponse::open(halo_iri()));
        let style = ScenePaintStyle::default();
        let overlays = visual_overlays(&g, &projection, &style);
        assert_eq!(overlays.len(), 1, "one halo over the targeted node");
        let a = rect_alpha(&overlays[0]);
        assert!(
            (a - 0.6).abs() < 1.0e-3,
            "alpha tracks the field value: {a}"
        );
    }

    #[test]
    fn force_core_response_is_not_a_visual_overlay() {
        let (g, projection) = graph_field_and_projection(CouplingResponse::AttractToMin);
        assert!(visual_overlays(&g, &projection, &ScenePaintStyle::default()).is_empty());
    }

    #[test]
    fn unrecognized_visual_iri_is_skipped() {
        let (g, projection) = graph_field_and_projection(CouplingResponse::open(format!(
            "{COUPLING_VOCAB}visual/sparkle"
        )));
        assert!(visual_overlays(&g, &projection, &ScenePaintStyle::default()).is_empty());
    }

    #[test]
    fn target_far_from_field_gets_no_overlay() {
        let (g, _) = graph_field_and_projection(CouplingResponse::open(halo_iri()));
        let node = g.nodes().next().unwrap().0;
        let far = Projection {
            nodes: vec![PositionedNode {
                node,
                position: PortablePoint::new(5_000.0, 0.0),
                radius: 10.0,
            }],
            ..Projection::empty()
        };
        assert!(visual_overlays(&g, &far, &ScenePaintStyle::default()).is_empty());
    }

    #[test]
    fn with_visuals_splices_overlay_inside_the_transform() {
        let (g, projection) = graph_field_and_projection(CouplingResponse::open(halo_iri()));
        let base = paint_projection(
            &projection,
            DeviceIntSize::new(100, 100),
            Camera::default(),
            &ScenePaintStyle::default(),
            0,
        );
        let with = paint_projection_with_visuals(
            &g,
            &projection,
            DeviceIntSize::new(100, 100),
            Camera::default(),
            &ScenePaintStyle::default(),
            0,
        );
        use paint_list_api::PaintList;
        assert_eq!(
            with.commands().len(),
            base.commands().len() + 1,
            "exactly the one halo overlay was spliced in"
        );
        assert!(matches!(
            with.commands().last(),
            Some(PaintCmd::PopTransform)
        ));
    }
}
