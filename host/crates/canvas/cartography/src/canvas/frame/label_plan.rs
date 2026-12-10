// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Feeds the density-adaptive label rule (`label_density.rs`) from the canvas.

use super::label_density::{
    DEFAULT_LABEL_LIMIT, LabelCandidate, LabelPriority, LabelRect, estimate_width, plan_labels,
};
use super::*;

impl Canvas {
    /// The label limit when the host sets none.
    pub const DEFAULT_LABEL_LIMIT: usize = DEFAULT_LABEL_LIMIT;

    /// The most nodes in view the Map labels in full; the host passes it in.
    /// Zero never labels all (the grammar's own rule at every count).
    pub fn set_label_limit(&mut self, limit: usize) {
        self.grammar.label_limit = Some(limit);
    }

    /// The label limit in force: the host's, else [`DEFAULT_LABEL_LIMIT`].
    pub fn label_limit(&self) -> usize {
        self.grammar.label_limit.unwrap_or(DEFAULT_LABEL_LIMIT)
    }

    /// The nodes whose caption is drawn under the body this frame. Empty when
    /// the grammar is off (every node is captioned beside its tile already),
    /// when more nodes are in view than the limit, or when the limit is zero.
    /// `on_screen` is every node in view; under the node tier only `drawn`
    /// (the nodes holding a gnode) can show a caption.
    pub(super) fn plan_node_labels(
        &self,
        on_screen: &HashSet<NodeKey>,
        drawn: Option<&HashSet<NodeKey>>,
    ) -> HashSet<NodeKey> {
        if !self.graph_grammar {
            return HashSet::new();
        }
        let focused = self.focused_key();
        let candidates: Vec<LabelCandidate<NodeKey>> = on_screen
            .iter()
            .filter_map(|&key| {
                let body = self.node_billboard(key)?;
                let rect = body.screen_rect();
                let captioned = drawn.is_none_or(|set| set.contains(&key))
                    && !self.node_representation_class(key).contains("glyph");
                Some(LabelCandidate {
                    key,
                    body: LabelRect::new(rect.min.x, rect.min.y, rect.max.x, rect.max.y),
                    priority: if Some(key) == focused {
                        LabelPriority::Focused
                    } else if self.selected.contains(&key) {
                        LabelPriority::Selected
                    } else {
                        LabelPriority::Other
                    },
                    text: captioned.then(|| self.graph.node_display_label(key)),
                    scale: body.zoom,
                })
            })
            .collect();
        plan_labels(&candidates, self.label_limit(), &estimate_width)
            .map(|placed| placed.into_iter().map(|label| label.key).collect())
            .unwrap_or_default()
    }
}