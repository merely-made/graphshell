/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Checks the control stylesheets against the control-token rule and writes
//! their expanded form, where each `var(--cambium-<name>)` carries its legacy
//! aliases and theme default from the token table.

use std::{env, fs, path::PathBuf};

#[allow(dead_code)]
mod control_tokens {
    include!("src/control_tokens/model.rs");
    include!("src/control_tokens/table.rs");
}

use control_tokens::{CONTROL_TOKENS, ControlSheet, check_control_stylesheet, expand_control_tokens};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/control_tokens/model.rs");
    println!("cargo:rerun-if-changed=src/control_tokens/table.rs");
    let source = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir")).join("src");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("out dir"));
    let mut failures = Vec::new();
    for sheet in ControlSheet::ALL {
        let path = source.join(sheet.file());
        println!("cargo:rerun-if-changed={}", path.display());
        let css = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        if let Err(errors) = check_control_stylesheet(&css, sheet, CONTROL_TOKENS) {
            failures.extend(errors.into_iter().map(|error| format!("{}: {error}", sheet.file())));
        }
        match expand_control_tokens(&css, CONTROL_TOKENS) {
            Ok(expanded) => fs::write(out.join(sheet.file()), expanded)
                .unwrap_or_else(|error| panic!("write {}: {error}", sheet.file())),
            Err(errors) => {
                failures.extend(errors.into_iter().map(|error| format!("{}: {error}", sheet.file())));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "control stylesheets break the control-token rule:\n  {}",
        failures.join("\n  ")
    );
}
