// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The `mere:script` WIT world lives once, at `wit/world.wit` in this package.
//!
//! This script publishes the directory holding it as Cargo `links` metadata
//! (`DEP_GRAPHSHELL_ENDPOINT_WIT` in a dependent's build script), so a host that
//! binds other worlds of the same package can read the one copy instead of
//! keeping its own. It also binds the value interfaces when the `values`
//! feature is on (wasm components D1), and `projection-session` over them when `wit` is
//! (capability door D18).

fn main() {
    let wit_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wit");
    println!("cargo::metadata=wit={}", wit_dir.display());

    #[cfg(feature = "values")]
    {
        const VALUES: [&str; 6] = [
            "scenes",
            "scores",
            "sheets",
            "projections",
            "block-adapter",
            "viewer",
        ];
        let wit = wit_dir.join("world.wit");
        println!("cargo::rerun-if-changed={}", wit.display());
        let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let values = script_witgen::generate_values(&wit, &VALUES).expect("the values bind");
        std::fs::write(out.join("values.rs"), values).unwrap();
        let cross: String = VALUES
            .iter()
            .map(|name| {
                let home = format!("$crate::values::{}", name.replace('-', "_"));
                script_witgen::generate_cross(&wit, name, &home)
                    .expect("the values cross")
            })
            .collect();
        std::fs::write(out.join("cross.rs"), cross).unwrap();

        #[cfg(feature = "wit")]
        {
            let bound = [("projections", "crate::values::projections")];
            let session = script_witgen::generate_with(&wit, "projection-session", &bound)
                .expect("projection-session binds");
            std::fs::write(out.join("projection_session.rs"), session).unwrap();
        }
    }
}
