// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Builds the parser and viewer fixture components and tells the crate where they land, for
//! the `test-support` feature.

use guest_build::{Guest, build_guest, materialize_wit};

const PARSER: Guest =
    Guest { dir: "guest-parser", artifact: "parser_fixture_guest.wasm", watch: &[] };
const VIEWER: Guest =
    Guest { dir: "guest-viewer", artifact: "viewer_fixture_guest.wasm", watch: &[] };

fn main() {
    materialize_wit();
    for (var, guest) in [
        ("MOD_HOST_PARSER_FIXTURE_WASM", &PARSER),
        ("MOD_HOST_VIEWER_FIXTURE_WASM", &VIEWER),
    ] {
        println!("cargo::rustc-env={var}={}", guest.path().display());
    }
    println!("cargo::rerun-if-env-changed=MOD_HOST_SKIP_FIXTURE");
    if std::env::var_os("MOD_HOST_SKIP_FIXTURE").is_none() {
        build_guest(&PARSER);
        build_guest(&VIEWER);
    }
}
