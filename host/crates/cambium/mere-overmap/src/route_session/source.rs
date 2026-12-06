// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The disclosed graph material, hydrated once and handed to the view as the
//! one source every graph view of the session projects.

use super::*;
use mere_view::{GraphSource, SAVED_SCENE_LAYOUT};

/// The arrangements every reading offers, after the saved scene when there is one.
const LAYOUTS: [(&str, &str); 3] = [
    ("spectral.default", "Spectral"),
    ("grid.default", "Grid"),
    ("phyllotaxis.default", "Spiral"),
];

impl MereRouteSession {
    /// Hydrate checked material into the kernel graph the view draws.
    pub(super) fn hydrate(&mut self, material: &crate::wire::SessionGraphV1) -> Result<(), String> {
        let graph = material.clone().into_graph()?;
        self.stamp += 1;
        let read_only = material.read_only || self.reader;
        self.source = Some(GraphSource::new(graph, self.stamp, read_only));
        Ok(())
    }

    /// This panel as a reader: it saves no view or attention and treats every
    /// reading as read-only. The owner window reads this way.
    #[must_use]
    pub fn reader(mut self) -> Self {
        self.reader = true;
        self.read_only = true;
        self
    }

    /// Whether this reading writes nothing back: the owner said so, or this
    /// panel is a reader.
    pub fn read_only(&self) -> bool {
        self.read_only
    }

    /// The hydrated graph, when the owner disclosed complete material.
    pub fn source(&self) -> Option<&GraphSource> {
        self.source.as_ref()
    }

    /// The layout a reading opens on when the application saved none: the
    /// session's saved scene when it has one.
    pub fn default_layout(&self) -> &'static str {
        if self.source.as_ref().is_some_and(GraphSource::has_saved_scene) {
            SAVED_SCENE_LAYOUT
        } else {
            LAYOUTS[0].0
        }
    }

    /// Put the source in the model: the graph, its list projection, and the
    /// layouts it can open on.
    pub(super) fn fill_source(&mut self) {
        if let Some(source) = &self.source {
            self.model.graph = source.graph_model();
        }
        self.model.source = self.source.clone();
        let scene = self.default_layout() == SAVED_SCENE_LAYOUT;
        self.model.layouts = scene
            .then_some((SAVED_SCENE_LAYOUT, "Saved scene"))
            .into_iter()
            .chain(LAYOUTS)
            .map(|(id, label)| (id.into(), label.into()))
            .collect();
        self.model.layout = self.default_layout().into();
    }
}
