// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Every control stylesheet of this crate. The build script includes this file
// too, so it names only `control_tokens` items. To add a sheet: put its
// `.css` under `src/`, its table beside these, and its constant in
// `CONTROL_SHEETS`.

/// The prefix of this crate's control tokens as custom properties.
pub const MERE_VIEW_PREFIX: &str = "--mere-view-";

/// Variable prefixes from before control tokens: none, this crate's sheets
/// read no older variables.
pub const LEGACY_PREFIXES: [&str; 0] = [];

/// Selectors whose corner radii draw a mark and are not design decisions: none.
pub const DRAWN_SELECTORS: [&str; 0] = [];

/// Selectors whose padding and gaps this crate's layout code counts with.
pub const MEASURED_SELECTORS: [&str; 4] = [
    ".mere-view-overmap",
    ".mere-view-container",
    ".mere-view-card",
    ".mere-view-popover-layer",
];

include!("mere_view.rs");

/// Every control stylesheet of this crate.
pub const CONTROL_SHEETS: &[&ControlSheet] = &[&MERE_VIEW];
