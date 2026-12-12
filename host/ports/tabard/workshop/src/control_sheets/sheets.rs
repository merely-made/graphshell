// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Every control stylesheet of this crate. The build script includes this file
// too, so it names only `control_tokens` items. To add a sheet: put its
// `.css` under `src/`, its table beside these, and its constant in
// `CONTROL_SHEETS`.

/// The prefix of the workshop's control tokens as custom properties.
pub const WORKSHOP_PREFIX: &str = "--workshop-";

/// Variable prefixes from before control tokens. `instrument.css` reads
/// `--workspace-*`; `workshop.css` declares `--titlebar-padding` as an alias
/// the Cambium title bar still reads.
pub const LEGACY_PREFIXES: [&str; 2] = ["--workspace-", "--titlebar-"];

/// Selectors whose corner radii draw a mark and are not design decisions.
pub const DRAWN_SELECTORS: [&str; 1] = [".tabard-mark"];

/// Selectors whose padding and gaps this crate's layout code counts with.
pub const MEASURED_SELECTORS: [&str; 0] = [];

include!("workshop.rs");
include!("workshop_instrument.rs");
include!("font_role.rs");

/// Every control stylesheet of this crate.
pub const CONTROL_SHEETS: &[&ControlSheet] = &[&WORKSHOP, &WORKSHOP_INSTRUMENT, &FONT_ROLE];
