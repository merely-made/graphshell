// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The goal surface's retained pages, door wire form, shared fixture, and
//! optional Cambium traversal view (`goal-surface-view`).

mod facts;
pub mod door;
pub mod fixture;
mod provider;
#[cfg(test)]
mod door_tests;

#[cfg(feature = "goal-surface-view")]
mod model;
#[cfg(feature = "goal-surface-view")]
mod model_view;
#[cfg(feature = "goal-surface-model")]
pub mod model_path;
#[cfg(feature = "goal-surface-model")]
mod model_controls;
#[cfg(feature = "goal-surface-view")]
mod surface;
#[cfg(feature = "goal-surface-view")]
mod view_model;
#[cfg(feature = "goal-surface-view")]
pub mod view;
#[cfg(all(test, feature = "goal-surface-view"))]
mod surface_tests;
#[cfg(all(test, feature = "goal-surface-model"))]
mod model_tests;

pub use facts::{ConceptFact, GraphFacts};
pub use provider::{
    LoadBounds, Origin, PagesProvider, RetainedPage, RetainedPages, record_text, resource_of,
    source_id,
};

#[cfg(feature = "goal-surface-view")]
pub use fleece::retained_traversal::RetainedTraversalReceipt;
#[cfg(feature = "goal-surface-view")]
pub use model::{
    Budgets, CONTEXT_CHARS, GoalRunView, MAX_SNIPPETS, ModelPick, ModelRun, ModelVisit, Outcome,
    Passage, Segment, Snippet, StepView, VisitView, failure_reason, passage, selection_reason,
    snippet, stop_reason, verdict_label,
};
#[cfg(feature = "goal-surface-view")]
pub use model_view::score;
#[cfg(feature = "goal-surface-view")]
pub use surface::{GoalSurface, Start};
#[cfg(feature = "goal-surface-view")]
pub use view::{CSS, view};
