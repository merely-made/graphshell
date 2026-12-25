use std::collections::HashMap;

use crate::Projection;
use kernel::geometry::PortablePoint;
use kernel::graph::NodeKey;
use paint_list_api::{
    ColorF, CommonPlacement, DeviceIntSize, EngineId, LayoutPoint, LayoutRect, LayoutTransform,
    PaintCmd, PaintList, PathCommand, PathData, RectItem, StrokeCap, StrokeItem, StrokeJoin,
    TransformKind, TransformSpec,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CanvasPaintList {
    commands: Vec<PaintCmd>,
    viewport: DeviceIntSize,
    generation: u64,
}

impl PaintList for CanvasPaintList {
    fn engine_id(&self) -> EngineId {
        EngineId::UNASSIGNED
    }
    fn viewport(&self) -> DeviceIntSize {
        self.viewport
    }
    fn generation_id(&self) -> u64 {
        self.generation
    }
    fn commands(&self) -> &[PaintCmd] {
        &self.commands
    }
}

impl CanvasPaintList {
    pub fn splice_world_overlays(&mut self, overlays: impl IntoIterator<Item = PaintCmd>) {
        let before_pop = self.commands.len().saturating_sub(1);
        self.commands.splice(before_pop..before_pop, overlays);
    }

    pub fn splice_world_underlay(&mut self, overlays: impl IntoIterator<Item = PaintCmd>) {
        let after_push = self.commands.len().min(1);
        self.commands.splice(after_push..after_push, overlays);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub offset: (f32, f32),
    pub zoom: f32,
    pub yaw: f32,
    pub tilt: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            offset: (0.0, 0.0),
            zoom: 1.0,
            yaw: 0.0,
            tilt: 1.0,
        }
    }
}

impl Camera {
    pub fn is_valid(&self) -> bool {
        let determinant = self.zoom * self.zoom * self.tilt;
        self.offset.0.is_finite()
            && self.offset.1.is_finite()
            && self.zoom.is_finite()
            && self.zoom >= f32::EPSILON
            && self.yaw.is_finite()
            && self.tilt.is_finite()
            && self.tilt >= f32::EPSILON
            && self.tilt <= 1.0
            && determinant.is_finite()
            && determinant > 0.0
    }

    pub fn to_screen(&self, world: PortablePoint) -> (f32, f32) {
        let (s, c) = self.yaw.sin_cos();
        let rx = world.x * c - world.y * s;
        let ry = world.x * s + world.y * c;
        (
            rx * self.zoom + self.offset.0,
            ry * self.tilt * self.zoom + self.offset.1,
        )
    }

    pub fn to_world(&self, screen: (f32, f32)) -> PortablePoint {
        let z = self.zoom.max(f32::EPSILON);
        let t = self.tilt.max(f32::EPSILON);
        let px = (screen.0 - self.offset.0) / z;
        let py = (screen.1 - self.offset.1) / (z * t);
        let (s, c) = self.yaw.sin_cos();
        PortablePoint::new(px * c + py * s, -px * s + py * c)
    }

    pub fn ground_transform(&self) -> LayoutTransform {
        let (s, c) = self.yaw.sin_cos();
        let z = self.zoom;
        let tz = self.tilt * self.zoom;
        LayoutTransform::new(
            c * z,
            s * tz,
            0.0,
            0.0,
            -s * z,
            c * tz,
            0.0,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            self.offset.0,
            self.offset.1,
            0.0,
            1.0,
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ScenePaintStyle {
    pub node_color: ColorF,
    pub default_node_radius: f32,
    pub edge_color: ColorF,
    pub edge_width: f32,
}

impl Default for ScenePaintStyle {
    fn default() -> Self {
        Self {
            node_color: ColorF::new(0.55, 0.72, 0.92, 1.0),
            default_node_radius: 18.0,
            edge_color: ColorF::new(0.5, 0.5, 0.55, 0.7),
            edge_width: 1.5,
        }
    }
}

fn pt(p: PortablePoint) -> LayoutPoint {
    LayoutPoint::new(p.x, p.y)
}

pub fn paint_projection(
    projection: &Projection,
    viewport: DeviceIntSize,
    camera: Camera,
    style: &ScenePaintStyle,
    generation: u64,
) -> CanvasPaintList {
    paint_projection_filtered(projection, viewport, camera, style, generation, |_| true)
}

pub fn paint_projection_filtered(
    projection: &Projection,
    viewport: DeviceIntSize,
    camera: Camera,
    style: &ScenePaintStyle,
    generation: u64,
    draw_node: impl Fn(NodeKey) -> bool,
) -> CanvasPaintList {
    let mut commands = Vec::with_capacity(projection.edges.len() + projection.nodes.len() + 2);

    let transform = camera.ground_transform();
    commands.push(PaintCmd::PushTransform(TransformSpec {
        origin: LayoutPoint::zero(),
        transform,
        kind: TransformKind::Standard,
    }));

    let node_pos: HashMap<NodeKey, PortablePoint> = projection
        .nodes
        .iter()
        .map(|n| (n.node, n.position))
        .collect();
    let node_radius: HashMap<NodeKey, f32> = projection
        .nodes
        .iter()
        .map(|n| {
            (
                n.node,
                if n.radius > 0.0 {
                    n.radius
                } else {
                    style.default_node_radius
                },
            )
        })
        .collect();
    let radius_of = |key: &NodeKey| {
        node_radius
            .get(key)
            .copied()
            .unwrap_or(style.default_node_radius)
    };

    for edge in &projection.edges {
        let polyline: Vec<LayoutPoint> = if edge.path.len() >= 2 {
            edge.path.iter().map(|p| pt(*p)).collect()
        } else {
            match (node_pos.get(&edge.from), node_pos.get(&edge.to)) {
                (Some(&a), Some(&b)) => {
                    trim_to_faces(a, b, radius_of(&edge.from), radius_of(&edge.to))
                },
                _ => continue,
            }
        };
        let mut path_cmds = Vec::with_capacity(polyline.len());
        path_cmds.push(PathCommand::MoveTo(polyline[0]));
        for p in &polyline[1..] {
            path_cmds.push(PathCommand::LineTo(*p));
        }
        commands.push(PaintCmd::DrawStroke(StrokeItem {
            placement: CommonPlacement::new(bounds_of(&polyline)),
            path: PathData {
                commands: path_cmds,
            },
            color: style.edge_color,
            width: (style.edge_width * edge.weight.max(1.0)).min(style.edge_width * 4.0),
            cap: StrokeCap::Round,
            join: StrokeJoin::Round,
            dash: None,
        }));
    }

    for node in &projection.nodes {
        if !draw_node(node.node) {
            continue;
        }
        let r = if node.radius > 0.0 {
            node.radius
        } else {
            style.default_node_radius
        };
        let c = pt(node.position);
        let bounds = LayoutRect::new(
            LayoutPoint::new(c.x - r, c.y - r),
            LayoutPoint::new(c.x + r, c.y + r),
        );
        commands.push(PaintCmd::DrawRect(RectItem {
            placement: CommonPlacement::new(bounds),
            color: style.node_color,
        }));
    }

    commands.push(PaintCmd::PopTransform);

    CanvasPaintList {
        commands,
        viewport,
        generation,
    }
}

fn trim_to_faces(a: PortablePoint, b: PortablePoint, ra: f32, rb: f32) -> Vec<LayoutPoint> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist <= ra + rb + 1.0 {
        return vec![pt(a), pt(b)];
    }
    let (ux, uy) = (dx / dist, dy / dist);
    vec![
        LayoutPoint::new(a.x + ux * ra, a.y + uy * ra),
        LayoutPoint::new(b.x - ux * rb, b.y - uy * rb),
    ]
}

fn bounds_of(points: &[LayoutPoint]) -> LayoutRect {
    let mut min = points[0];
    let mut max = points[0];
    for p in &points[1..] {
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
    }
    LayoutRect::new(min, max)
}

#[cfg(test)]
#[path = "scene_paint/tests.rs"]
mod tests;
