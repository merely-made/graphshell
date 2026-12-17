// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Build-script support for the guest hosts.
//!
//! A host depends on `graphshell-endpoint` normally, so Cargo hands its build script
//! `DEP_GRAPHSHELL_ENDPOINT_WIT`. [`materialize_wit`] copies that world to
//! `crates/script/wit/world.wit` (ignored by git), because the bindgen macros take only
//! literal paths. [`build_guest`] compiles a fixture guest for `wasm32-wasip2`.

use std::path::{Path, PathBuf};
use std::process::Command;

/// The repository the guests name the contract crates by.
const CONTRACT_GIT: &str = "https://github.com/merely-made/graphshell.git";

/// The contract crates a guest may pull from [`CONTRACT_GIT`].
const CONTRACT_CRATES: &[&str] = &[
    "chirograph",
    "graphshell-endpoint",
    "hest",
    "sceno",
    "scenotime",
    "script-wire",
    "script-witgen",
    "vector-sheet",
];

/// A guest workspace inside the host's package.
pub struct Guest {
    /// Its directory, from the package root.
    pub dir: &'static str,
    /// The component it builds.
    pub artifact: &'static str,
    /// What else it is built from, from the package root.
    pub watch: &'static [&'static str],
}

impl Guest {
    /// Where the build leaves the component.
    #[must_use]
    pub fn path(&self) -> PathBuf {
        package_root()
            .join(self.dir)
            .join("target/wasm32-wasip2/release")
            .join(self.artifact)
    }
}

fn package_root() -> PathBuf {
    std::env::var_os("CARGO_MANIFEST_DIR")
        .expect("CARGO_MANIFEST_DIR")
        .into()
}

fn wit_dir() -> PathBuf {
    std::env::var_os("DEP_GRAPHSHELL_ENDPOINT_WIT")
        .expect("graphshell-endpoint's build metadata names its wit directory")
        .into()
}

/// Place the `mere:script` world beside the hosts.
///
/// # Panics
///
/// Outside a build script of a crate that depends on `graphshell-endpoint`, or when the
/// file cannot be written: nothing after it could compile.
pub fn materialize_wit() {
    let source = wit_dir().join("world.wit");
    println!("cargo::rerun-if-changed={}", source.display());
    let target_dir = package_root().join("../wit");
    let target = target_dir.join("world.wit");
    let wanted = std::fs::read(&source).expect("read graphshell-endpoint's WIT world");
    if std::fs::read(&target).ok().as_deref() == Some(wanted.as_slice()) {
        return;
    }
    std::fs::create_dir_all(&target_dir).expect("create crates/script/wit");
    // Several hosts materialise the same file in parallel: write beside it, then rename.
    let staged = target_dir.join(format!("world.wit.{}.tmp", std::process::id()));
    std::fs::write(&staged, &wanted).expect("stage the WIT world");
    std::fs::rename(&staged, &target).expect("place the WIT world");
}

/// Each contract crate in this checkout, found beside graphshell-endpoint.
fn contract_crates() -> Vec<(&'static str, String)> {
    let wit = wit_dir();
    let Some(crates) = wit.parent().and_then(Path::parent) else {
        return Vec::new();
    };
    CONTRACT_CRATES
        .iter()
        .map(|&name| (name, crates.join(name)))
        .filter(|(_, dir)| dir.join("Cargo.toml").exists())
        .map(|(name, dir)| (name, dir.display().to_string().replace('\\', "/")))
        .collect()
}

/// Build `guest`. A failure warns and returns: the host library needs no wasm, and the
/// tests that load the component fail naming the command to run.
pub fn build_guest(guest: &Guest) {
    let Guest {
        dir,
        artifact,
        watch,
    } = guest;
    let root = package_root().join(dir);
    let Ok(manifest) = std::fs::read_to_string(root.join("Cargo.toml")) else {
        println!("cargo::warning={dir}: no Cargo.toml; skipping guest build");
        return;
    };
    for input in ["src", "Cargo.toml"] {
        println!("cargo::rerun-if-changed={}", root.join(input).display());
    }
    // No lock is tracked; one on disk is part of the guest's inputs when it is there.
    for input in ["Cargo.lock", "rust-toolchain.toml"] {
        if root.join(input).exists() {
            println!("cargo::rerun-if-changed={}", root.join(input).display());
        }
    }
    println!("cargo::rerun-if-changed=../wit/world.wit");
    for path in *watch {
        println!("cargo::rerun-if-changed={path}");
    }

    let mut cmd = Command::new("cargo");
    cmd.current_dir(&root)
        .args(["build", "--target", "wasm32-wasip2", "--release"]);
    // Build against this checkout's contract crates, not `main`'s, so a change to the
    // contract is tested by its own guests.
    if manifest.contains(CONTRACT_GIT) {
        for (name, path) in contract_crates() {
            println!("cargo::rerun-if-changed={path}/src");
            cmd.arg("--config")
                .arg(format!("patch.'{CONTRACT_GIT}'.{name}.path='{path}'"));
        }
    }
    // The guest is its own workspace with its own toolchain: drop the parent cargo's
    // environment, but keep the caller's cache and resource limit.
    for (key, _) in std::env::vars() {
        let keep = key == "CARGO_HOME" || key == "CARGO_BUILD_JOBS";
        let parents = ["CARGO", "RUSTC", "RUSTUP"]
            .iter()
            .any(|p| key.starts_with(p))
            || ["RUSTFLAGS", "RUSTDOCFLAGS", "TARGET"].contains(&key.as_str());
        if parents && !keep {
            cmd.env_remove(key);
        }
    }
    match cmd.status() {
        Ok(status) if status.success() => {
            if !guest.path().exists() {
                println!("cargo::warning={dir}: the build succeeded but left no {artifact}");
            }
        },
        Ok(status) => failed(guest, &format!("guest build failed ({status})")),
        Err(err) => failed(guest, &format!("could not run cargo ({err})")),
    }
}

/// Take the last build's component away, so no test passes on it.
fn failed(guest: &Guest, why: &str) {
    println!("cargo::warning={}: {why}", guest.dir);
    let _ = std::fs::remove_file(guest.path());
}
