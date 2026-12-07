// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The Meaning channel when the `meaning` feature is off (meaning-feature D1).
//!
//! The canvas keeps its call sites. Nothing is ever embedded, so no snapshot
//! exists and the laws read Meaning groups as site, as they do before a first
//! run lands.

use super::Canvas;

/// Never built: without the feature there is nothing to snapshot.
pub(crate) enum MeaningSnapshot {}

#[derive(Default)]
pub(crate) struct MeaningState;

impl MeaningState {
    pub(crate) fn snapshot(&self) -> Option<&MeaningSnapshot> {
        None
    }

    pub(crate) fn forget_graph(&mut self) {}
}

impl Canvas {
    pub(crate) fn refresh_meaning(&mut self) -> bool {
        false
    }

    pub(crate) fn sync_meaning(&mut self) {}

    pub(crate) fn meaning_pending(&self) -> bool {
        false
    }
}
