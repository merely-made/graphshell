// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Builds the `block-guest` fixture component and tells the crate where it lands, for the
//! `test-support` feature: other crates' tests take it from here, not by a path.

use guest_build::{Guest, build_guest, materialize_wit};

const FIXTURE: Guest = Guest { dir: "guest", artifact: "block_fixture_guest.wasm", watch: &[] };

fn main() {
    materialize_wit();
    println!(
        "cargo::rustc-env=BLOCK_HOST_FIXTURE_GUEST_WASM={}",
        FIXTURE.path().display()
    );
    // Product guests come from the caller; only tests need the fixture.
    println!("cargo::rerun-if-env-changed=BLOCK_HOST_SKIP_FIXTURE");
    if std::env::var_os("BLOCK_HOST_SKIP_FIXTURE").is_none() {
        build_guest(&FIXTURE);
    }
}
