//! The route between two pages: one bright line behind the pages it joins,
//! with an arrowhead on every step in the order it is read.

use uuid::Uuid;

use super::super::fold_projection::FOLD_SUMMARY_RADIUS;
use super::super::node_billboard::{NodeBillboard, Projector};
use super::super::node_looks::marks;
use super::super::palette;
use super::body_paint::silhouette;
use super::*;

const LINE: f32 = 4.0;
const CASING: f32 = 9.0;
const HALO: f32 = 5.0;
const ARROW: f32 = 15.0;
const INK: [u8; 3] = [12, 16, 24];

/// Pages in reading order. Each neighbouring pair is a step.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RouteEmphasis {
    pub members: Vec<Uuid>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Seat {
    Page(NodeBillboard),
    Fold { center: Point2D<f32>, radius: f32 },
}

impl Seat {
    fn foot(self) -> Point2D<f32> {
        match self {
            Self::Page(body) => body.ground_anchor,
            Self::Fold { center, .. } => center,
        }
    }

    fn radius(self) -> f32 {
        match self {
            Self::Page(body) => body.local_side * body.zoom * 0.5,
            Self::Fold { radius, .. } => radius,
        }
    }

    fn halo(self) -> (NodeShape, LayoutRect, f32) {
        let (shape, center, half, round) = match self {
            Self::Page(body) => (
                body.silhouette,
                body.center,
                self.radius(),
                body.corner_radius * body.zoom,
            ),
            Self::Fold { center, radius } => (NodeShape::Square, center, radius, 0.0),
        };
        let half = half + HALO;
        let rect = LayoutRect::new(
            LayoutPoint::new(center.x - half, center.y - half),
            LayoutPoint::new(center.x + half, center.y + half),
        );
        (shape, rect, round + HALO)
    }
}

fn rgb(color: [u8; 3]) -> ColorF {
    let [r, g, b] = palette::unit(color);
    ColorF::new(r, g, b, 1.0)
}

fn draw(
    path: PathData,
    bounds: LayoutRect,
    fill: Option<[u8; 3]>,
    stroke: Option<([u8; 3], f32)>,
) -> PaintCmd {
    let pad = stroke.map_or(0.0, |(_, width)| width);
    PaintCmd::DrawPath(PathItem {
        placement: CommonPlacement::new(bounds.inflate(pad, pad)),
        path,
        fill: fill.map(rgb),
        stroke: stroke.map(|(color, width)| StrokeStyle {
            color: rgb(color),
            width,
            cap: StrokeCap::Round,
            join: StrokeJoin::Round,
            dash: None,
        }),
    })
}

fn bounds(points: &[Point2D<f32>]) -> LayoutRect {
    let mut min = LayoutPoint::new(f32::MAX, f32::MAX);
    let mut max = LayoutPoint::new(f32::MIN, f32::MIN);
    for point in points {
        min = min.min(LayoutPoint::new(point.x, point.y));
        max = max.max(LayoutPoint::new(point.x, point.y));
    }
    LayoutRect::new(min, max)
}

fn polyline(points: &[Point2D<f32>], closed: bool) -> PathData {
    let mut commands: Vec<PathCommand> = points
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let point = LayoutPoint::new(point.x, point.y);
            if index == 0 {
                PathCommand::MoveTo(point)
            } else {
                PathCommand::LineTo(point)
            }
        })
        .collect();
    if closed {
        commands.push(PathCommand::Close);
    }
    PathData { commands }
}

/// A point `along` a line, with the direction of travel there.
fn at_length(points: &[Point2D<f32>], mut along: f32) -> Option<(Point2D<f32>, (f32, f32))> {
    for pair in points.windows(2) {
        let step = pair[1] - pair[0];
        let length = step.length();
        if length <= f32::EPSILON {
            continue;
        }
        if along <= length {
            return Some((
                pair[0] + step * (along / length),
                (step.x / length, step.y / length),
            ));
        }
        along -= length;
    }
    None
}

fn arrow(points: &[Point2D<f32>], from: Seat, to: Seat) -> Option<[Point2D<f32>; 3]> {
    let whole: f32 = points.windows(2).map(|p| (p[1] - p[0]).length()).sum();
    let open = whole - from.radius() - to.radius() - 2.0 * HALO;
    if !open.is_finite() || open < ARROW {
        return None;
    }
    let (middle, (x, y)) = at_length(points, from.radius() + HALO + open * 0.5)?;
    let half = ARROW * 0.5;
    let back = Point2D::new(middle.x - x * half, middle.y - y * half);
    Some([
        Point2D::new(middle.x + x * half, middle.y + y * half),
        Point2D::new(back.x - y * half, back.y + x * half),
        Point2D::new(back.x + y * half, back.y - x * half),
    ])
}

impl Canvas {
    pub fn set_route(&mut self, route: Option<RouteEmphasis>) {
        self.route = route.filter(|route| !route.members.is_empty());
    }

    pub fn route(&self) -> Option<&RouteEmphasis> {
        self.route.as_ref()
    }

    /// Route pages this Map leaves out. A page inside a fold is on the Map.
    pub fn route_members_off_map(&self) -> Vec<Uuid> {
        self.route
            .iter()
            .flat_map(|route| &route.members)
            .copied()
            .filter(|member| {
                !self
                    .graph
                    .get_node_key_by_id(*member)
                    .is_some_and(|key| self.scope_holds(key))
            })
            .collect()
    }

    pub(crate) fn route_keys(&self) -> Vec<NodeKey> {
        self.route
            .iter()
            .flat_map(|route| &route.members)
            .filter_map(|member| self.graph.get_node_key_by_id(*member))
            .collect()
    }

    fn route_seat(&self, member: Uuid, folds: &[FoldProjection]) -> Option<(NodeKey, Seat)> {
        let key = self.graph.get_node_key_by_id(member)?;
        if !self.scope_holds(key) {
            return None;
        }
        let place = |key| {
            self.places
                .get(key)
                .map(|at| PortablePoint::new(at.x, at.y))
        };
        let page = |key| {
            let solid = self
                .looks
                .look(key)?
                .solid(self.graph_grammar, marks::attention(self.looks.marks(key)));
            Some(Seat::Page(
                Projector::new(self.camera)?.place(place(key)?, solid)?,
            ))
        };
        let seat = match folds.iter().find(|fold| fold.hides(key)) {
            None => page(key)?,
            Some(FoldProjection {
                stand_in: Some(stand_in),
                ..
            }) => page(*stand_in)?,
            Some(fold) => {
                let (x, y) = self.camera.to_screen(fold.summary_center(place)?);
                Seat::Fold {
                    center: Point2D::new(x, y),
                    radius: FOLD_SUMMARY_RADIUS * self.camera.zoom,
                }
            },
        };
        Some((key, seat))
    }

    pub(super) fn route_cmds(&self, folds: &[FoldProjection]) -> Vec<PaintCmd> {
        let Some(route) = &self.route else {
            return Vec::new();
        };
        let seats: Vec<_> = route
            .members
            .iter()
            .map(|member| self.route_seat(*member, folds))
            .collect();
        let bent = if self.links_respond() {
            self.placed_link_segments(self.world_viewport())
        } else {
            Vec::new()
        };
        let mut lines = Vec::new();
        let mut arrows = Vec::new();
        for pair in seats.windows(2) {
            let (Some((a, from)), Some((b, to))) = (pair[0], pair[1]) else {
                continue;
            };
            if from == to {
                continue;
            }
            let drawn = bent.iter().find_map(|link| {
                let ends = (link.appearance.display_from, link.appearance.display_to);
                let mut points: Vec<_> = link
                    .points
                    .iter()
                    .map(|point| {
                        let at = PortablePoint::new(point.x, point.y);
                        let (x, y) = self.camera.to_screen(at);
                        Point2D::new(x, y)
                    })
                    .collect();
                if ends == (b, a) {
                    points.reverse();
                }
                (ends == (a, b) || ends == (b, a)).then_some(points)
            });
            let line = drawn.unwrap_or_else(|| vec![from.foot(), to.foot()]);
            if line.iter().any(|point| !point.is_finite()) {
                continue;
            }
            arrows.extend(arrow(&line, from, to));
            lines.push(line);
        }
        let mut halos: Vec<Seat> = Vec::new();
        for (_, seat) in seats.into_iter().flatten() {
            if !halos.contains(&seat) {
                halos.push(seat);
            }
        }
        let light = palette::CAPTION_FG;
        let mut cmds = Vec::new();
        for (color, width, spread) in [(INK, CASING, CASING - LINE), (light, LINE, 0.0)] {
            for line in &lines {
                cmds.push(draw(
                    polyline(line, false),
                    bounds(line),
                    None,
                    Some((color, width)),
                ));
            }
            for (shape, rect, round) in halos.iter().map(|seat| seat.halo()) {
                cmds.push(draw(
                    silhouette(shape, rect, round),
                    rect,
                    Some(color),
                    (spread > 0.0).then_some((color, spread)),
                ));
            }
        }
        for tip in &arrows {
            for (color, stroke) in [(INK, Some((INK, CASING - LINE))), (light, None)] {
                cmds.push(draw(polyline(tip, true), bounds(tip), Some(color), stroke));
            }
        }
        cmds
    }
}

#[cfg(test)]
#[path = "route_mark_tests.rs"]
mod tests;
