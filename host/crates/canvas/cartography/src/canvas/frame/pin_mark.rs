use super::super::build::circle_path;
use super::super::palette;
use super::*;

pub(super) const HEAD_RADIUS: f32 = 4.5;
const REACH: f32 = 10.0;
const INK: [u8; 3] = [12, 16, 24];

fn line(from: LayoutPoint, to: LayoutPoint) -> PathData {
    PathData {
        commands: vec![PathCommand::MoveTo(from), PathCommand::LineTo(to)],
    }
}

fn path_item(path: PathData, fill: Option<ColorF>, stroke: Option<(ColorF, f32)>) -> PaintCmd {
    let (mut min, mut max) = (
        LayoutPoint::new(f32::MAX, f32::MAX),
        LayoutPoint::new(f32::MIN, f32::MIN),
    );
    for command in &path.commands {
        if let PathCommand::MoveTo(p) | PathCommand::LineTo(p) = command {
            min = min.min(*p);
            max = max.max(*p);
        }
    }
    let pad = stroke.map_or(0.0, |(_, width)| width);
    PaintCmd::DrawPath(PathItem {
        placement: CommonPlacement::new(LayoutRect::new(
            LayoutPoint::new(min.x - pad, min.y - pad),
            LayoutPoint::new(max.x + pad, max.y + pad),
        )),
        path,
        fill,
        stroke: stroke.map(|(color, width)| StrokeStyle {
            color,
            width,
            cap: StrokeCap::Round,
            join: StrokeJoin::Round,
            dash: None,
        }),
    })
}

impl Canvas {
    /// Head centre and foot of the mark drawn on a foreground-pinned page.
    pub(super) fn pin_mark_at(
        &self,
        key: NodeKey,
        pos: PortablePoint,
    ) -> Option<(LayoutPoint, LayoutPoint)> {
        let body = self.node_billboard_at(key, pos)?;
        let half = body.local_side * body.zoom * 0.5;
        let edge = if body.silhouette.outline().is_some() {
            half * 0.5
        } else {
            half - body.corner_radius * body.zoom * (1.0 - std::f32::consts::FRAC_1_SQRT_2)
        };
        let at = |out: f32| LayoutPoint::new(body.center.x - out, body.center.y - out);
        Some((at(edge + REACH * std::f32::consts::FRAC_1_SQRT_2), at(edge)))
    }

    pub(super) fn pin_mark_cmds(
        &self,
        on_screen: &HashSet<NodeKey>,
        positions: &HashMap<NodeKey, PortablePoint>,
    ) -> Vec<PaintCmd> {
        let rgb = |c: [u8; 3]| {
            let [r, g, b] = palette::unit(c);
            ColorF::new(r, g, b, 1.0)
        };
        let (ink, light) = (rgb(INK), rgb(palette::CAPTION_FG));
        self.grammar
            .attention_book()
            .foreground_pins()
            .iter()
            .filter(|key| on_screen.contains(key))
            .filter_map(|key| {
                let pos = positions.get(key).copied().or_else(|| {
                    let p = self.view.position_of(*key)?;
                    Some(PortablePoint::new(p.x, p.y))
                })?;
                self.pin_mark_at(*key, pos)
            })
            .flat_map(|(head, foot)| {
                [
                    path_item(line(head, foot), None, Some((ink, 5.0))),
                    path_item(circle_path(head, HEAD_RADIUS + 1.5, 20), Some(ink), None),
                    path_item(line(head, foot), None, Some((light, 2.0))),
                    path_item(circle_path(head, HEAD_RADIUS, 20), Some(light), None),
                ]
            })
            .collect()
    }
}
