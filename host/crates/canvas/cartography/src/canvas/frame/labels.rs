use euclid::default::{Box2D, Point2D};
use genet_scripted_dom::{NodeId as DomNodeId, ScriptedDom};
use layout_dom_api::LayoutDom;

use super::bodies::ScreenBody;
use crate::canvas::Canvas;
use scenery::labels::{LabelSettings, LabelSide, LabelWish, Sides, cut_end, label_rect, place_labels};
use sceno::{Rect, Size2, Vec2};
use crate::canvas::node_looks::{Rung, marks};

pub const DEFAULT_LABEL_BUDGET: usize = 40;
pub const CAPTION_MAX_CHARS: usize = 24;
pub(crate) const UNLABELLED: &str = " gnode-unlabelled";
const CAPTION_CHAR_PX: f32 = 7.5;
const CAPTION_LINE_PX: f32 = 18.0;
const CAPTION_GAP_PX: f32 = 2.0;

pub(crate) fn caption_text(label: &str) -> String {
    cut_end(label, CAPTION_MAX_CHARS).into_owned()
}

pub(crate) fn set_caption(dom: &mut ScriptedDom, caption: DomNodeId, label: &str) {
    let text = dom
        .dom_children(caption)
        .next()
        .filter(|text| dom.text(*text).is_some());
    dom.set_text_content(text.unwrap_or(caption), label);
}

const CAPTION_FONT_PX: f32 = 14.0;
const CAPTION_MAX_SCALE: f32 = 4.0;
const CAPTION_LEGIBLE_PX: f32 = 4.0;

pub(crate) fn caption_style(scale: f32) -> String {
    if scale == 1.0 {
        String::new()
    } else {
        format!("transform: scale({scale}); transform-origin: 50% 0;")
    }
}

pub(crate) fn caption_scale(zoom: f32, min_px: Option<f32>) -> f32 {
    let Some(min_px) = min_px else { return 1.0 };
    let on_screen = CAPTION_FONT_PX * zoom;
    if !(on_screen > 0.0) || on_screen >= min_px {
        return 1.0;
    }
    ((min_px / on_screen).min(CAPTION_MAX_SCALE) * 20.0).round() / 20.0
}

const LOOK_PAST_BUDGET: usize = 64;

fn choose_labels(wishes: impl IntoIterator<Item=LabelWish>, budget: usize) -> Vec<scenery::labels::PlacedLabel> {
    place_labels(wishes, &[], Size2::default(), &LabelSettings {
        budget, look_past: LOOK_PAST_BUDGET, spacing: 0., inside: false, drop_crowded: true,
    })
}

impl Canvas {
    fn labels_all_in_view(&self, in_view: usize) -> bool {
        self.node_tier.labels_all_when_few && in_view <= self.node_tier.label_budget
    }

    fn caption_wish(&self, item: &ScreenBody, scale: f32) -> LabelWish {
        let chars = self.map_label(item.instance).chars().take(CAPTION_MAX_CHARS).count();
        let bounds = item.bounds;
        let zoom = item.body.zoom;
        LabelWish {
            instance: item.instance,
            body: Rect::new(Vec2::new(bounds.min.x, bounds.min.y), Size2::new(bounds.width(), bounds.height())),
            text: Size2::new(chars as f32 * CAPTION_CHAR_PX * zoom * scale, CAPTION_LINE_PX * zoom * scale),
            gap: CAPTION_GAP_PX * zoom,
            sides: Sides::only(LabelSide::Below),
            squeeze: false,
        }
    }

    pub(super) fn map_caption_rect(&self, item: &ScreenBody, scale: f32) -> Box2D<f32> {
        let r = label_rect(&self.caption_wish(item, scale), LabelSide::Below, Size2::default(), false);
        Box2D::new(Point2D::new(r.origin.x, r.origin.y), Point2D::new(r.origin.x + r.size.w, r.origin.y + r.size.h))
    }

    pub(super) fn label_bodies(&self, bodies: &mut [ScreenBody]) {
        let budget = self.node_tier.label_budget;
        let scale = caption_scale(self.camera.zoom, self.caption_min_px);
        if CAPTION_FONT_PX * self.camera.zoom * scale < CAPTION_LEGIBLE_PX {
            return;
        }
        let everyone = self.labels_all_in_view(bodies.len());
        let mut waiting: Vec<(bool, f32, usize)> = bodies
            .iter()
            .enumerate()
            .filter(|(_, body)| {
                body.look.rung != Rung::Glyph && (everyone || self.grammar_labels(body.marks))
            })
            .map(|(index, body)| (!body.has(marks::FIRST), body.from_centre, index))
            .collect();
        scenery::cull::keep_first(&mut waiting, budget.saturating_mul(LOOK_PAST_BUDGET), |a, b| {
            a.0.cmp(&b.0)
                .then(a.1.total_cmp(&b.1))
                .then(bodies[a.2].instance.cmp(&bodies[b.2].instance))
        });
        let captions = waiting.iter().map(|&(_, _, index)| self.caption_wish(&bodies[index], scale));
        let mut chosen = choose_labels(captions, budget).into_iter().peekable();
        for (_, _, index) in waiting {
            let Some(label) = chosen.peek() else {break};
            if label.instance == bodies[index].instance {
                bodies[index].marks |= marks::LABELLED;
                chosen.next();
            }
        }
    }

    pub fn set_label_budget(&mut self, budget: usize) {
        self.node_tier.label_budget = budget;
    }

    pub fn label_budget(&self) -> usize {
        self.node_tier.label_budget
    }

    pub fn set_labels_all_when_few(&mut self, on: bool) {
        self.node_tier.labels_all_when_few = on;
    }

    pub fn labels_all_when_few(&self) -> bool {
        self.node_tier.labels_all_when_few
    }

    pub fn set_caption_min_px(&mut self, min_px: Option<f32>) {
        self.caption_min_px = min_px.filter(|px| px.is_finite() && *px > 0.0);
    }

    pub fn caption_min_px(&self) -> Option<f32> {
        self.caption_min_px
    }

    pub fn set_node_font(&mut self, bytes: Vec<u8>) {
        self.node_font = Some(bytes);
        self.apply_node_font();
    }

    pub fn has_node_font(&self) -> bool {
        self.node_font.is_some()
    }

    pub(crate) fn apply_node_font(&mut self) {
        self.caption_scale = 1.0;
        let Some(bytes) = self.node_font.clone() else {
            return;
        };
        if let Err(error) = self
            .node_document
            .replace_generic_font_resources([("sans-serif".to_string(), bytes)])
        {
            tracing::warn!(?error, "canvas: node font refused");
        }
    }

    pub(crate) fn caption_nodes(&self) -> Vec<genet_scripted_dom::NodeId> {
        self.node_tier
            .dom
            .iter()
            .map(|element| element.caption)
            .collect()
    }

    pub fn caption_report(&self) -> String {
        use layout_dom_api::{LayoutDom, LocalName, Namespace};
        let dom = self.node_document.dom();
        let mut out = format!(
            "zoom={} tier={} as_dom={} grammar={} at_rest={}",
            self.camera.zoom,
            self.gpu_node_tier_active(),
            self.render_gnodes_as_dom,
            self.graph_grammar,
            self.grammar_labels_at_rest
        );
        for (id, slot) in self.node_tier.assigner.holders().take(6) {
            let gnode = self.node_tier.dom[slot].gnode;
            let caption = dom.dom_children(gnode).next();
            let class = dom
                .attribute(gnode, &Namespace::from(""), &LocalName::from("class"))
                .unwrap_or_default();
            out.push_str(&format!(
                " | {} [{}] visible={:?} box={:?}",
                self.map_label(id),
                class,
                caption.map(|c| self.node_document.rendered_visible(c)),
                caption.and_then(|c| self.node_document.fragment_rect(c)),
            ));
        }
        out
    }
}

#[cfg(test)]
#[path = "labels_tests.rs"]
mod tests;
