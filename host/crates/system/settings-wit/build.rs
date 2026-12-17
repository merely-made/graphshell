// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Binds `mere:script`'s settings interface (capability door K1, D22).

fn main() {
    // The world lives once, in graphshell-endpoint's package (Graphshell repository).
    let wit_dir = std::env::var("DEP_GRAPHSHELL_ENDPOINT_WIT")
        .expect("graphshell-endpoint's build metadata names its wit directory");
    let wit = std::path::Path::new(&wit_dir).join("world.wit");
    println!("cargo::rerun-if-changed={}", wit.display());
    let src = script_witgen::generate(&wit, "settings").expect("settings binds");
    let cross = script_witgen::generate_cross(&wit, "settings", "$crate::bindings")
        .expect("settings crosses");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("settings.rs"), src).unwrap();
    std::fs::write(out.join("cross.rs"), cross).unwrap();
}
