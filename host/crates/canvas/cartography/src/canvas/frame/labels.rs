use std::collections::HashSet;

use euclid::default::{Box2D, Point2D};
use genet_scripted_dom::{NodeId as DomNodeId, ScriptedDom};
use kernel::geometry::PortablePoint;
use kernel::graph::NodeKey;
use layout_dom_api::{LayoutDom, LayoutDomMut};

use crate::canvas::Canvas;
use crate::canvas::grammar_view::GrammarFrame;
use crate::canvas::node_billboard::NodeBillboard;

pub const DEFAULT_LABEL_BUDGET: usize = 40;
pub const CAPTION_MAX_CHARS: usize = 24;
pub(crate) const UNLABELLED: &str = " gnode-unlabelled";
const CAPTION_CHAR_PX: f32 = 7.5;
const CAPTION_LINE_PX: f32 = 18.0;
const CAPTION_GAP_PX: f32 = 2.0;

pub(crate) fn caption_text(label: &str) -> String {
    if label.chars().count() <= CAPTION_MAX_CHARS {
        return label.to_string();
    }
    let mut cut: String = label.chars().take(CAPTION_MAX_CHARS - 1).collect();
    cut.push('…');
    cut
}

/// Edits the caption's text in place, so only that caption is laid out again.
pub(crate) fn set_caption(dom: &mut ScriptedDom, caption: DomNodeId, label: &str) {
    let text = dom
        .dom_children(caption)
        .next()
        .filter(|text| dom.text(*text).is_some());
    dom.set_text_content(text.unwrap_or(caption), label);
}

pub(crate) fn caption_rect(body: NodeBillboard, chars: usize, scale: f32) -> Box2D<f32> {
    let half_width = (chars as f32 * CAPTION_CHAR_PX) * body.zoom * scale * 0.5;
    let top = body.center.y + (body.local_side * 0.5 + CAPTION_GAP_PX) * body.zoom;
    Box2D::new(
        Point2D::new(body.center.x - half_width, top),
        Point2D::new(
            body.center.x + half_width,
            top + CAPTION_LINE_PX * body.zoom * scale,
        ),
    )
}

const CAPTION_FONT_PX: f32 = 14.0;
const CAPTION_MAX_SCALE: f32 = 4.0;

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

pub(crate) struct LabelCandidate {
    pub key: NodeKey,
    pub rect: Box2D<f32>,
    pub priority: bool,
    pub dist2: f32,
}

pub(crate) fn choose_labels(candidates: &mut [LabelCandidate], budget: usize) -> HashSet<NodeKey> {
    candidates.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then(a.dist2.total_cmp(&b.dist2))
    });
    let mut placed: Vec<Box2D<f32>> = Vec::new();
    let mut labelled = HashSet::new();
    for candidate in candidates.iter() {
        if labelled.len() >= budget {
            break;
        }
        if placed.iter().any(|rect| rect.intersects(&candidate.rect)) {
            continue;
        }
        placed.push(candidate.rect);
        labelled.insert(candidate.key);
    }
    labelled
}

impl Canvas {
    pub(super) fn labelled_nodes(
        &self,
        keys: &[NodeKey],
        position: impl Fn(NodeKey) -> Option<PortablePoint>,
        grammar: &Option<GrammarFrame>,
        (w, h): (u32, u32),
    ) -> HashSet<NodeKey> {
        let cursor = Point2D::new(self.cursor.0, self.cursor.1);
        let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
        let mut candidates: Vec<LabelCandidate> = keys
            .iter()
            .filter(|key| {
                grammar
                    .as_ref()
                    .is_none_or(|frame| frame.labelled.contains(*key))
            })
            .filter(|key| self.node_representation_class(**key) != " gnode-representation-glyph")
            .filter_map(|&key| {
                let body = self.node_billboard_at(key, position(key)?)?;
                let chars = caption_text(&self.graph.node_display_label(key))
                    .chars()
                    .count();
                Some(LabelCandidate {
                    key,
                    rect: caption_rect(body, chars, caption_scale(body.zoom, self.caption_min_px)),
                    priority: self.selected.contains(&key)
                        || self.pinned_nodes.contains(&key)
                        || body.contains_screen(cursor),
                    dist2: (body.center.x - cx).powi(2) + (body.center.y - cy).powi(2),
                })
            })
            .collect();
        choose_labels(&mut candidates, self.node_tier.label_budget)
    }

    pub fn set_label_budget(&mut self, budget: usize) {
        self.node_tier.label_budget = budget;
    }

    pub fn label_budget(&self) -> usize {
        self.node_tier.label_budget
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
        use layout_dom_api::LayoutDom;
        if !self.node_tier.dom.is_empty() {
            return self
                .node_tier
                .dom
                .iter()
                .map(|element| element.caption)
                .collect();
        }
        let dom = self.node_document.dom();
        self.gnode_of
            .values()
            .filter_map(|gnode| dom.dom_children(*gnode).next())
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
        for (key, gnode) in self.gnode_of.iter().take(6) {
            let caption = dom.dom_children(*gnode).next();
            let class = dom
                .attribute(*gnode, &Namespace::from(""), &LocalName::from("class"))
                .unwrap_or_default();
            out.push_str(&format!(
                " | {} [{}] visible={:?} box={:?}",
                self.graph.node_display_label(*key),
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
