// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! `PackHost` (macro packs MP0): the install list, levels, history and
//! provenance, headless. Moved from Turnstone's command packs CP4 tests.

use std::fs;
use std::path::{Path, PathBuf};

use hest::EffectClass;
use hest::menu::{Command, CommandSet};

use crate::{CommandContext, Level, PACKS_DIR, PackHost};

const SCHEMA: &str = "test.pack/v1";
const TARGET: &str = "app";

const MANIFEST: &str = r#"abi = 1
mod_id = "demo-pack"
display_name = "Demo pack"
mod_type = "lua"

[grants]
classes = ["Curation"]

[[contributes]]
kind = "command"
id = "demo-pack:fit"
label = "Demo: fit the view"
effect = "Curation"
source = "fit.lua"

[[contributes]]
kind = "command"
id = "demo-pack:reload"
label = "Demo: reload the page"
effect = "ExternalEffect"
source = "reload.lua"
"#;

/// Write the demo pack under `to/demo-pack`.
fn demo_pack(to: &Path) -> PathBuf {
    let root = to.join("demo-pack");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("mod.toml"), MANIFEST).unwrap();
    fs::write(root.join("fit.lua"), "command(\"view:fit\", \"\")\n").unwrap();
    fs::write(root.join("reload.lua"), "command(\"nav:reload\", \"\")\n").unwrap();
    root
}

fn host_set() -> CommandSet {
    let mut set = CommandSet::new();
    for (id, effect) in [
        ("view:fit", EffectClass::Curation),
        ("nav:reload", EffectClass::ExternalEffect),
    ] {
        set.register(Command::new(id, id, "host", effect));
    }
    set
}

#[test]
fn a_pack_installs_runs_is_refused_and_reloads_to_changed_behaviour() {
    let dir = tempfile::tempdir().unwrap();
    let root = demo_pack(dir.path());
    let host = PackHost::open(dir.path(), SCHEMA);
    host.offer(&host_set());
    assert_eq!(host.install(&root, Level::Conformant).unwrap(), "demo-pack");
    let ids: Vec<_> = host
        .commands_for(TARGET)
        .into_iter()
        .map(|c| c.id)
        .collect();
    assert_eq!(ids, ["demo-pack:fit", "demo-pack:reload"]);
    let context = CommandContext::new();
    assert_eq!(
        host.run("demo-pack:fit", &context).unwrap()[0].id,
        "view:fit"
    );
    let refused = host.run("demo-pack:reload", &context).unwrap_err();
    assert!(refused.contains("not granted nav:reload"), "{refused}");
    assert!(host.status_lines()[0].contains("not granted"));
    assert!(host.refusals()[0].contains("not granted"));

    let manifest = root.join("mod.toml");
    let edited = MANIFEST.replace("[\"Curation\"]", "[\"Curation\", \"ExternalEffect\"]");
    fs::write(&manifest, edited).unwrap();
    host.reload("demo-pack").unwrap();
    assert_eq!(
        host.run("demo-pack:reload", &context).unwrap()[0].id,
        "nav:reload"
    );
}

#[test]
fn a_failed_reload_is_kept_and_the_last_good_pack_stays_active() {
    let dir = tempfile::tempdir().unwrap();
    let root = demo_pack(dir.path());
    let host = PackHost::open(dir.path(), SCHEMA);
    host.offer(&host_set());
    host.install(&root, Level::Conformant).unwrap();
    fs::write(root.join("mod.toml"), "not = [toml").unwrap();
    assert!(host.reload("demo-pack").is_err());
    assert!(host.rows()[0].last_failure.is_some());
    assert_eq!(host.reload_all().len(), 1);
    assert!(host.run("demo-pack:fit", &CommandContext::new()).is_ok());
}

#[test]
fn the_list_survives_a_restart_and_levels_change_in_place() {
    let dir = tempfile::tempdir().unwrap();
    let root = demo_pack(&dir.path().join(PACKS_DIR));
    let host = PackHost::open(dir.path(), SCHEMA);
    host.install(&root, Level::Conformant).unwrap();
    assert!(host.listing().available.is_empty());
    host.set_level("demo-pack", Level::Dev).unwrap();
    assert_eq!(host.rows()[0].level, Level::Dev);
    assert_eq!(host.rows()[0].name, "Demo pack");
    let again = PackHost::open(dir.path(), SCHEMA);
    assert_eq!(again.rows()[0].level, Level::Dev);
    again.unload("demo-pack").unwrap();
    assert!(again.rows().is_empty());
    assert_eq!(again.listing().available, [root]);
}

#[test]
fn a_detailed_run_names_the_pack_level_and_the_hash_of_the_text_that_ran() {
    let dir = tempfile::tempdir().unwrap();
    let root = demo_pack(dir.path());
    let host = PackHost::open(dir.path(), SCHEMA);
    host.offer(&host_set());
    host.install(&root, Level::Conformant).unwrap();
    let context = CommandContext::new();
    let pinned = host.run_detailed("demo-pack:fit", &context).unwrap();
    assert_eq!(pinned.pack, "demo-pack");
    assert_eq!(pinned.pack_name, "Demo pack");
    assert_eq!(pinned.label, "Demo: fit the view");
    assert_eq!(pinned.level, Level::Conformant);
    assert_eq!(pinned.source_sha256.len(), 64);

    // A conformant pack keeps running the admitted text after an edit.
    fs::write(
        root.join("fit.lua"),
        "-- edited\ncommand(\"view:fit\", \"\")\n",
    )
    .unwrap();
    let still = host.run_detailed("demo-pack:fit", &context).unwrap();
    assert_eq!(still.source_sha256, pinned.source_sha256);

    // Dev mode reads live, and the hash follows the bytes that ran.
    host.set_level("demo-pack", Level::Dev).unwrap();
    let live = host.run_detailed("demo-pack:fit", &context).unwrap();
    assert_eq!(live.level, Level::Dev);
    assert_ne!(live.source_sha256, pinned.source_sha256);
}
