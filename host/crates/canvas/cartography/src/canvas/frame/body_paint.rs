use super::super::palette;
use super::bodies::ScreenBody;
use super::*;
use crate::canvas::node_looks::{NodeLook, Rung, marks};
use scenograph::attention::Attention;
use scenograph::suggestion::SuggestionMark;

const ROUND_FROM_PX: f32 = 0.75;
const CURVE: f32 = 0.552_284_8;
const RING: f32 = 2.0;
const LIVE_RING: f32 = 3.0;
const SUGGESTION_OPACITY: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BodyInk {
    pub fill: Option<[u8; 3]>,
    pub ring_out: f32,
    pub ring_in: f32,
    pub underline: bool,
    pub opacity: f32,
}

fn ink(rgb: [u8; 3], alpha: f32) -> ColorF {
    let [r, g, b] = palette::unit(rgb);
    ColorF::new(r, g, b, alpha)
}

pub(super) fn silhouette(shape: NodeShape, rect: LayoutRect, radius: f32) -> PathData {
    let (min, max) = (rect.min, rect.max);
    if let Some(outline) = shape.outline() {
        let (cx, cy) = ((min.x + max.x) * 0.5, (min.y + max.y) * 0.5);
        let (w, h) = (max.x - min.x, max.y - min.y);
        let mut commands: Vec<PathCommand> = outline
            .iter()
            .enumerate()
            .map(|(index, (x, y))| {
                let point = LayoutPoint::new(cx + x * w, cy + y * h);
                if index == 0 {
                    PathCommand::MoveTo(point)
                } else {
                    PathCommand::LineTo(point)
                }
            })
            .collect();
        commands.push(PathCommand::Close);
        return PathData { commands };
    }
    let r = radius.min((max.x - min.x) * 0.5).min((max.y - min.y) * 0.5);
    let k = r * (1.0 - CURVE);
    let at = LayoutPoint::new;
    let curve = |control1, control2, to| PathCommand::CurveTo {
        control1,
        control2,
        to,
    };
    PathData {
        commands: vec![
            PathCommand::MoveTo(at(min.x + r, min.y)),
            PathCommand::LineTo(at(max.x - r, min.y)),
            curve(
                at(max.x - k, min.y),
                at(max.x, min.y + k),
                at(max.x, min.y + r),
            ),
            PathCommand::LineTo(at(max.x, max.y - r)),
            curve(
                at(max.x, max.y - k),
                at(max.x - k, max.y),
                at(max.x - r, max.y),
            ),
            PathCommand::LineTo(at(min.x + r, max.y)),
            curve(
                at(min.x + k, max.y),
                at(min.x, max.y - k),
                at(min.x, max.y - r),
            ),
            PathCommand::LineTo(at(min.x, min.y + r)),
            curve(
                at(min.x, min.y + k),
                at(min.x + k, min.y),
                at(min.x + r, min.y),
            ),
            PathCommand::Close,
        ],
    }
}

fn filled(shape: NodeShape, rect: LayoutRect, radius: f32, color: ColorF) -> PaintCmd {
    let placement = CommonPlacement::new(rect);
    if shape.outline().is_none() && radius < ROUND_FROM_PX {
        return PaintCmd::DrawRect(RectItem { placement, color });
    }
    PaintCmd::DrawPath(PathItem {
        placement,
        path: silhouette(shape, rect, radius),
        fill: Some(color),
        stroke: None,
    })
}

fn ringed(shape: NodeShape, rect: LayoutRect, radius: f32, color: ColorF, width: f32) -> PaintCmd {
    PaintCmd::DrawPath(PathItem {
        placement: CommonPlacement::new(rect.inflate(width, width)),
        path: silhouette(shape, rect, radius),
        fill: None,
        stroke: Some(StrokeStyle {
            color,
            width,
            cap: StrokeCap::Butt,
            join: StrokeJoin::Miter,
            dash: None,
        }),
    })
}

impl Canvas {
    pub(crate) fn body_ink(&self, look: &NodeLook, marked: u16) -> BodyInk {
        let selected = marked & marks::SELECTED != 0;
        let mut out = BodyInk {
            fill: Some(palette::accent(selected, look.state).bg),
            ring_out: 0.0,
            ring_in: 0.0,
            underline: false,
            opacity: 1.0,
        };
        if self.graph_grammar {
            let attention = marks::attention(marked);
            if selected {
                out.fill = Some(palette::SELECTED.bg);
                out.ring_out = RING;
            } else {
                out.fill = self.grammar_fill(marked, look.category);
            }
            out.underline = attention == Attention::Retained;
            if attention == Attention::Suggestion {
                out.opacity = SUGGESTION_OPACITY;
                match self.grammar.suggestions.mark {
                    SuggestionMark::Dot => out.fill = Some(self.caption_ink()),
                    SuggestionMark::Ring => out.ring_in = RING,
                    _ => {},
                }
            }
        }
        if look.rung == Rung::LivePane {
            out.ring_out = out.ring_out.max(LIVE_RING);
        }
        out
    }

    #[cfg(test)]
    pub(super) fn body_cmds(&self, bodies: &[ScreenBody]) -> Vec<PaintCmd> {
        let mut cmds = Vec::new();
        for item in Self::paint_order(bodies) {
            if !item.has(marks::SEATED) {
                self.append_body(item, &mut cmds);
            }
        }
        cmds
    }

    pub(super) fn paint_order(bodies: &[ScreenBody]) -> Vec<&ScreenBody> {
        let mut order: Vec<_> = bodies.iter().collect();
        order.sort_unstable_by(|a, b| {
            a.body.depth.partial_cmp(&b.body.depth).expect("valid billboard depths")
                .then(a.key.cmp(&b.key))
        });
        order
    }

    pub(super) fn append_body(&self, item: &ScreenBody, cmds: &mut Vec<PaintCmd>) {
        let caption = self.caption_ink();
        let body = item.body;
        let look = self.body_ink(&item.look, item.marks);
        let rect = body.screen_rect();
        let rect = LayoutRect::new(
            LayoutPoint::new(rect.min.x, rect.min.y),
            LayoutPoint::new(rect.max.x, rect.max.y),
        );
        let (shape, zoom) = (body.silhouette, body.zoom);
        let boxed = shape.outline().is_none();
        let radius = body.corner_radius * zoom;
        let line = ink(caption, look.opacity);
        if boxed && look.ring_out > 0.0 {
            let width = look.ring_out * zoom;
            cmds.push(filled(shape, rect.inflate(width, width), radius + width, line));
        }
        if let Some(fill) = look.fill {
            cmds.push(filled(shape, rect, radius, ink(fill, look.opacity)));
        }
        if boxed && look.ring_in > 0.0 {
            let width = look.ring_in * zoom;
            let inner = rect.inflate(-width * 0.5, -width * 0.5);
            cmds.push(ringed(shape, inner, (radius - width * 0.5).max(0.0), line, width));
        }
        if boxed && look.underline {
            let foot = LayoutRect::new(
                LayoutPoint::new(rect.min.x, rect.max.y - RING * zoom),
                rect.max,
            );
            cmds.push(PaintCmd::DrawRect(RectItem {
                placement: CommonPlacement::new(foot),
                color: line,
            }));
        }
    }
}

#[cfg(test)]
#[path = "body_paint_tests.rs"]
mod tests;
