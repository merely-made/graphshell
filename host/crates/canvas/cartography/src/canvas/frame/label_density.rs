// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Density-adaptive node labels: when few nodes are in view, every node gets a
//! one-line label under it, and a label is dropped only where it would collide.
//!
//! This is the pure rule (no GPU, no DOM, no canvas). `label_plan.rs` feeds it
//! from the canvas and applies the answer.
//!
//! Order of precedence, highest first: the focused node, selected nodes, then
//! every other node in reading order (top edge, then left edge of its body).
//! Reading order is used because it depends only on geometry, so the answer is
//! the same whatever order the caller listed the nodes in, and it is what a
//! person scanning the Map expects to keep when two labels meet.

/// How many nodes in view the host lets the Map label in full unless it says
/// otherwise. Zero from the host means "never label all".
pub const DEFAULT_LABEL_LIMIT: usize = 40;

/// The widest a label gets, in node-local pixels (before zoom): the 36px tile
/// plus the 42px caption gutter on each side. Longer titles end in an ellipsis.
pub const LABEL_MAX_WIDTH_PX: f32 = 120.0;

/// One label line's height and its gap below the body, node-local pixels.
pub const LABEL_LINE_HEIGHT_PX: f32 = 18.0;
pub const LABEL_GAP_PX: f32 = 4.0;

/// The width estimate per character of the 14px caption face, node-local
/// pixels; the same estimate the backdrop label sheet uses.
pub const LABEL_CHAR_WIDTH_PX: f32 = 7.5;

/// Who wins a collision. Declaration order is precedence order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LabelPriority {
    Focused,
    Selected,
    Other,
}

/// A screen rectangle in canvas pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LabelRect {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

impl LabelRect {
    pub fn new(min_x: f32, min_y: f32, max_x: f32, max_y: f32) -> Self {
        Self { min_x, min_y, max_x, max_y }
    }

    /// Whether the two share area; rectangles that only touch do not overlap.
    pub fn overlaps(&self, other: &Self) -> bool {
        self.min_x < other.max_x
            && other.min_x < self.max_x
            && self.min_y < other.max_y
            && other.min_y < self.max_y
    }
}

/// A node in view. `text` is `None` for a node that draws no label (it still
/// counts as in view and its body still blocks other labels).
#[derive(Clone, Debug)]
pub struct LabelCandidate<K> {
    pub key: K,
    pub body: LabelRect,
    pub priority: LabelPriority,
    pub text: Option<String>,
    /// The node's screen zoom: label size and gap scale with its body.
    pub scale: f32,
}

/// A label that was kept, with the box it occupies.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedLabel<K> {
    pub key: K,
    pub rect: LabelRect,
}

/// The label that `text` would draw: centred under `body`, one line, at most
/// `LABEL_MAX_WIDTH_PX` wide before zoom. `measure` gives the unclipped width
/// of a line in node-local pixels.
pub fn label_box(body: &LabelRect, scale: f32, text: &str, measure: &dyn Fn(&str) -> f32) -> LabelRect {
    let width = measure(text).clamp(0.0, LABEL_MAX_WIDTH_PX) * scale;
    let centre = 0.5 * (body.min_x + body.max_x);
    let top = body.max_y + LABEL_GAP_PX * scale;
    LabelRect::new(
        centre - 0.5 * width,
        top,
        centre + 0.5 * width,
        top + LABEL_LINE_HEIGHT_PX * scale,
    )
}

/// The default width estimate: characters times [`LABEL_CHAR_WIDTH_PX`].
pub fn estimate_width(text: &str) -> f32 {
    text.chars().count() as f32 * LABEL_CHAR_WIDTH_PX
}

/// Decide which nodes get a label.
///
/// `None` means "not applicable, keep today's rule": the limit is zero or more
/// nodes are in view than the limit. Otherwise every node with text is a
/// candidate, taken in precedence order, and kept unless its label box overlaps
/// a label already kept or the body of any other node in view.
pub fn plan_labels<K: Copy + Eq>(
    nodes: &[LabelCandidate<K>],
    limit: usize,
    measure: &dyn Fn(&str) -> f32,
) -> Option<Vec<PlacedLabel<K>>> {
    if limit == 0 || nodes.len() > limit {
        return None;
    }
    let mut order: Vec<usize> = (0..nodes.len()).collect();
    order.sort_by(|&a, &b| {
        let (a, b) = (&nodes[a], &nodes[b]);
        a.priority
            .cmp(&b.priority)
            .then(a.body.min_y.total_cmp(&b.body.min_y))
            .then(a.body.min_x.total_cmp(&b.body.min_x))
            .then(a.body.max_x.total_cmp(&b.body.max_x))
            .then(a.body.max_y.total_cmp(&b.body.max_y))
            .then_with(|| a.text.cmp(&b.text))
    });
    let mut placed: Vec<PlacedLabel<K>> = Vec::new();
    for &i in &order {
        let node = &nodes[i];
        let Some(text) = &node.text else { continue };
        let rect = label_box(&node.body, node.scale, text, measure);
        let blocked = placed.iter().any(|p| p.rect.overlaps(&rect))
            || nodes
                .iter()
                .enumerate()
                .any(|(j, other)| j != i && other.body.overlaps(&rect));
        if !blocked {
            placed.push(PlacedLabel { key: node.key, rect });
        }
    }
    Some(placed)
}

#[cfg(test)]
#[path = "label_density_tests.rs"]
mod tests;