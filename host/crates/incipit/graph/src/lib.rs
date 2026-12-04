// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! `kernel`: Portable identity, authority, and mutation kernel.
//!
//! This crate must compile to `wasm32-unknown-unknown` with zero errors.
//! It contains no egui, wgpu, Servo, or platform I/O dependencies.
//!
//! Forbidden in this crate:
//! - `Uuid::new_v4()` outside `#[cfg(not(target_arch = "wasm32"))]` (WASM hosts provide IDs)
//! - `std::time::{Instant, SystemTime}::now()` (panics on browser WASM — use
//!   `PortableInstant` or the crate's `web_time`-backed wall-clock helpers)
//! - `#[wasm_bindgen]` / UniFFI annotations (belong in wrapper crates)
//! - any platform I/O (file, network, browser APIs)

pub mod accessibility;
pub mod address;
pub mod geometry;
pub mod graph;
pub mod old_form;
pub mod paint;
pub mod pane;
/// Settings/permissions scope hierarchy + the narrowing rule (R0 invariant).
pub mod permissions;
pub mod persistence;
/// Field-layer persistence DTOs (`PersistedField`/`PersistedCoupling`),
/// re-exported through [`persistence`]. Separate file to keep `persistence.rs`
/// under the per-file ceiling.
pub mod persistence_fields;
/// The surface edge record's persisted form (declared-lens D22).
pub mod persistence_surface_edge;
/// The surface half of the RDF projection and the contribution importer: the
/// legacy snapshot adapter, which leaves with the kernel at P8.
pub mod rdf;
pub mod time;
pub mod types;
/// Graphshell's workspace pack: the surface's traversal and arrangement terms.
pub mod workspace;

#[cfg(test)]
mod tests;
