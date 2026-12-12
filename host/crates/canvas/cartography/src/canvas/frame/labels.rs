// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Which gnodes show their caption this frame. Up to a budget, every node in
//! view is labelled; the ones the person is working with go first, then the
//! nearest the centre, and a caption that would overlap a better one's is
//! dropped. Under the graph grammar only the nodes it labels are candidates,
//! unless no more nodes are in view than the budget: then every node is.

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
pub(crate) fn caption_rect(body: NodeBillboard, chars: usize) -> Box2D<f32> {
    let half_width = (chars as f32 * CAPTION_CHAR_PX) * body.zoom * 0.5;
    let top = body.center.y + (body.local_side * 0.5 + CAPTION_GAP_PX) * body.zoom;
    Box2D::new(
        Point2D::new(body.center.x - half_width, top),
        Point2D::new(
            body.center.x + half_width,
            top + CAPTION_LINE_PX * body.zoom,
        ),
    )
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
    /// of them than the budget. Above it, the grammar's own choice of who is
    /// labelled stands.
    pub(super) fn labels_all_in_view(&self, in_view: usize) -> bool {
        in_view <= self.node_tier.label_budget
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
                    rect: caption_rect(body, chars),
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
}

#[cfg(test)]
#[path = "labels_tests.rs"]
mod tests;
