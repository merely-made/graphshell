// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Which gnodes show their caption this frame. Up to a budget, every node in
//! view is labelled; the ones the person is working with go first, then the
//! nearest the centre, and a caption that would overlap a better one's is
//! dropped. Under the graph grammar only the nodes it labels are candidates,
//! unless no more nodes are in view than the budget and the host keeps
//! [`Canvas::set_labels_all_when_few`] on (the default): then every node is.

use std::collections::HashSet;

use euclid::default::{Box2D, Point2D};
use kernel::geometry::PortablePoint;
use kernel::graph::NodeKey;

use crate::canvas::Canvas;
use crate::canvas::grammar_view::GrammarFrame;
use crate::canvas::node_billboard::NodeBillboard;

/// How many captions show at once unless the host says otherwise.
pub const DEFAULT_LABEL_BUDGET: usize = 40;
/// A caption longer than this many characters is cut with an ellipsis.
pub const CAPTION_MAX_CHARS: usize = 24;
/// The class a gnode carries while its caption is hidden.
pub(crate) const UNLABELLED: &str = " gnode-unlabelled";
/// The class the grammar gives a node it does not label; its rule hides the
/// caption too.
const QUIET: &str = " gnode-quiet";
/// Rough advance of one caption character, its line, and the gap under the
/// body, in the gnode's local pixels (the sheet's `.gcaption`).
const CAPTION_CHAR_PX: f32 = 7.5;
const CAPTION_LINE_PX: f32 = 18.0;
const CAPTION_GAP_PX: f32 = 2.0;

/// The caption's text: the label, cut to [`CAPTION_MAX_CHARS`].
pub(crate) fn caption_text(label: &str) -> String {
    if label.chars().count() <= CAPTION_MAX_CHARS {
        return label.to_string();
    }
    let mut cut: String = label.chars().take(CAPTION_MAX_CHARS - 1).collect();
    cut.push('…');
    cut
}

/// A gnode's class with this frame's caption choice applied. A hidden caption
/// adds [`UNLABELLED`]; a shown one drops the grammar's quiet, which would
/// hide it.
pub(crate) fn caption_class(mut class: String, labelled: bool) -> String {
    if labelled {
        class = class.replace(QUIET, "");
    } else {
        class.push_str(UNLABELLED);
    }
    class
}

/// The screen box a caption of `chars` characters takes, centred under `body`.
/// `scale` is the caption's own counter-scale ([`caption_scale`]).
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

/// The caption font size in the gnode's local pixels (the sheet's `.gcaption`).
const CAPTION_FONT_PX: f32 = 14.0;
/// The most a caption is enlarged against the camera.
const CAPTION_MAX_SCALE: f32 = 4.0;

/// How much a caption is enlarged so it reads at `min_px` on screen when the
/// camera has zoomed out: 1 when it already does, or when no minimum is set.
pub(crate) fn caption_scale(zoom: f32, min_px: Option<f32>) -> f32 {
    let Some(min_px) = min_px else { return 1.0 };
    let on_screen = CAPTION_FONT_PX * zoom;
    if !(on_screen > 0.0) || on_screen >= min_px {
        return 1.0;
    }
    // Quantized, so a slow zoom rewrites the captions a few times, not each frame.
    ((min_px / on_screen).min(CAPTION_MAX_SCALE) * 20.0).round() / 20.0
}

/// One caption that might show.
pub(crate) struct LabelCandidate {
    pub key: NodeKey,
    pub rect: Box2D<f32>,
    /// Selected, pinned or hovered.
    pub priority: bool,
    /// Squared distance from the viewport centre, px.
    pub dist2: f32,
}

/// The labelled nodes: best first, at most `budget`, none overlapping a
/// better one's caption.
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
    /// The label budget when the host sets none.
    pub const DEFAULT_LABEL_BUDGET: usize = DEFAULT_LABEL_BUDGET;

    /// Whether every node in view is a caption candidate this frame: no more
    /// of them than the budget, with the switch on. Above it, or with the
    /// switch off, the grammar's own choice of who is labelled stands.
    pub(super) fn labels_all_in_view(&self, in_view: usize) -> bool {
        self.node_tier.labels_all_when_few && in_view <= self.node_tier.label_budget
    }

    /// The nodes among `keys` whose caption shows this frame. A node whose
    /// caption a glyph face hides takes no place, and neither does one the
    /// grammar leaves unlabelled unless `everyone` is set
    /// ([`Self::labels_all_in_view`]).
    pub(super) fn labelled_nodes(
        &self,
        keys: &[NodeKey],
        position: impl Fn(NodeKey) -> Option<PortablePoint>,
        grammar: &Option<GrammarFrame>,
        (w, h): (u32, u32),
        everyone: bool,
    ) -> HashSet<NodeKey> {
        let cursor = Point2D::new(self.cursor.0, self.cursor.1);
        let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
        let mut candidates: Vec<LabelCandidate> = keys
            .iter()
            .filter(|key| {
                everyone
                    || grammar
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

    /// How many captions show at once.
    pub fn set_label_budget(&mut self, budget: usize) {
        self.node_tier.label_budget = budget;
    }

    pub fn label_budget(&self) -> usize {
        self.node_tier.label_budget
    }

    /// Whether every node in view is captioned while no more are in view than
    /// the budget (on by default). Off, the grammar's picks stand at any count.
    pub fn set_labels_all_when_few(&mut self, on: bool) {
        self.node_tier.labels_all_when_few = on;
    }

    pub fn labels_all_when_few(&self) -> bool {
        self.node_tier.labels_all_when_few
    }

    /// Keep captions at least `min_px` tall on screen when the camera zooms
    /// out (`None`, the default, scales them with their bodies).
    pub fn set_caption_min_px(&mut self, min_px: Option<f32>) {
        self.caption_min_px = min_px.filter(|px| px.is_finite() && *px > 0.0);
    }

    pub fn caption_min_px(&self) -> Option<f32> {
        self.caption_min_px
    }

    /// The face captions shape with. A host with no system fonts must give
    /// one; it is bound to `sans-serif`, the user-agent default family captions use.
    pub fn set_node_font(&mut self, bytes: Vec<u8>) {
        self.node_font = Some(bytes);
        self.apply_node_font();
    }

    pub fn has_node_font(&self) -> bool {
        self.node_font.is_some()
    }

    /// Bind the node font into the current node document (also after the
    /// document is rebuilt), and have the next frame rewrite caption scales.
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

    /// Every caption element in the node document.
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

    /// A one-line account of what the caption layer drew last frame: zoom,
    /// tier, and per node its class, caption visibility and caption box. For
    /// a host chasing captions it cannot see.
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
