/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Checks the control stylesheets against the control-token rule and writes
//! their expanded form, where each `var(--dramatis-pane-<name>)` carries its legacy
//! aliases and theme default from the sheet's token table.

use std::{env, path::PathBuf};

use control_tokens::{ControlSheet, control_tokens};

#[allow(dead_code)]
mod sheets {
    use super::{ControlSheet, control_tokens};
    include!("src/control_sheets/sheets.rs");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/control_sheets");
    let source = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir")).join("src");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("out dir"));
    control_tokens::build_sheets(&source, &out, sheets::CONTROL_SHEETS);
}
