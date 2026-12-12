// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Every control stylesheet of this crate. The build script includes this file
// too, so it names only `control_tokens` items. To add a sheet: put its
// `.css` under `src/`, its table beside these, and its constant in
// `CONTROL_SHEETS`.

/// The prefix of Cambium's control tokens as custom properties.
pub const CAMBIUM_PREFIX: &str = "--cambium-";

/// Variable prefixes from before control tokens.
pub const LEGACY_PREFIXES: [&str; 6] =
    ["--shell-", "--workspace-", "--titlebar-", "--scope-field-", "--menu-", "--syntax-"];

/// Selectors whose corner radii draw a mark and are not design decisions.
pub const DRAWN_SELECTORS: [&str; 7] = [
    ".shell-mark-",
    ".shell-icon-part",
    ".control-mark",
    ".scope-arrow",
    ".checkbox",
    ".toggle",
    ".radio-indicator",
];

/// Selectors whose padding and gaps this crate's layout code counts with.
pub const MEASURED_SELECTORS: [&str; 0] = [];

include!("shell.rs");
include!("title_bar.rs");
include!("workspace.rs");
include!("command_menu_bar.rs");
include!("status_bar.rs");
include!("backdrop_scene.rs");
include!("frisket.rs");
include!("graph_canvas.rs");
include!("projection_table.rs");
include!("highlight.rs");
include!("controls.rs");

/// Every control stylesheet of this crate.
pub const CONTROL_SHEETS: &[&ControlSheet] = &[
    &SHELL,
    &TITLE_BAR,
    &WORKSPACE,
    &COMMAND_MENU_BAR,
    &STATUS_BAR,
    &BACKDROP_SCENE,
    &FRISKET,
    &GRAPH_CANVAS,
    &PROJECTION_TABLE,
    &HIGHLIGHT,
    &CONTROLS,
];
