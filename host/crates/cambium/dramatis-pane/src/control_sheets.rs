/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! The Dramatis pane's control stylesheets and their tokens, `--dramatis-pane-<control>-<part>`,
//! listed as data in [`CONTROL_SHEETS`]. The model, the rule and the build
//! step are the `control_tokens` crate's; the build script runs them over
//! these sheets.

use control_tokens::control_tokens;
pub use control_tokens::{ControlSheet, ControlToken, ControlTokenKind};

include!("control_sheets/sheets.rs");
