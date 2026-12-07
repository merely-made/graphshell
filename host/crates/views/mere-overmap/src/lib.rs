// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The remote overmap: another device's or application's mere, read through
//! its mere route and shown as the mere view (Graphshell stack lift plan, L14
//! and R7).
//!
//! A resident serves a mere as a route with two projections, the mere's
//! sessions and the attached session's graph, and optionally its archive.
//! This crate is the reading side:
//!
//! - [`wire`]: the route's vocabulary, its projection names, intents, schemas
//!   and payloads. Always built; it carries no view and no connection.
//! - `route` (feature `view`): fills a [`mere_view::MereViewModel`] from the
//!   route's projection snapshots and turns the view's requests into the
//!   route's intents. It holds no connection.
//! - `route_session` (feature `view`): the event-driven panel over one
//!   admitted endpoint, on `graphshell_client::SessionDriver`. It never owns a
//!   store.
//!
//! The host obtains and admits the session itself, over whatever carrier it
//! has, and keeps its own identity and window. It is a sibling of `mere-view`
//! rather than a feature of it because every application embeds the view,
//! including hosts with a local mere and no session; this crate adds the
//! session client and chirograph only for hosts that read a route.


// pandect's graph-generic types over this crate's graph, one alias each (engine split D244).
pub(crate) type DroppedChoice = pandect::DroppedChoice<kernel::graph::Graph>;
pub(crate) type MergeConflict = pandect::MergeConflict<kernel::graph::Graph>;

pub mod graph_history;
pub mod wire;

#[cfg(all(feature = "saved-views", not(target_arch = "wasm32")))]
pub mod saved_views;

#[cfg(feature = "view")]
pub mod route;
#[cfg(feature = "view")]
pub mod route_session;

/// Native, ephemeral resident reads over an admitted application door.
#[cfg(all(feature = "resident", not(target_arch = "wasm32")))]
pub mod materialization;

/// Check that disclosed graph material belongs to the requested application
/// and the exact attached session position. Read-only material is valid.
pub fn validate_graph_material(
    envelope: &wire::SessionGraphV1,
    application: &str,
    session: pandect::SessionId,
    epoch: scenotime::SceneEpoch,
    revision: scenotime::Revision,
) -> Result<(), String> {
    if envelope.schema != wire::SESSION_GRAPH_SCHEMA
        || envelope.application != application
        || envelope.session != session
        || envelope.epoch != epoch
        || envelope.revision != revision
    {
        return Err(
            "The graph material has another application, session or acknowledged position.".into(),
        );
    }
    Ok(())
}

/// Private desktop owner-window protocol and its open-only focus hint.
mod record_fields;
pub mod owner_window;
