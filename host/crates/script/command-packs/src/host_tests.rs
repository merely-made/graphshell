use std::fs;
use std::path::{Path, PathBuf};

use hest::EffectClass;
use hest::menu::{Command, CommandSet};

use crate::{CommandContext, Level, PACKS_DIR, PackHost, RunOutcome};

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
fn a_detailed_run_names_the_pack_level_and_the_exact_pack_that_ran() {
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
    assert_eq!(pinned.digest(), host.rows()[0].digest);

    fs::write(
        root.join("fit.lua"),
        "-- edited\ncommand(\"view:fit\", \"\")\n",
    )
    .unwrap();
    let still = host.run_detailed("demo-pack:fit", &context).unwrap();
    assert_eq!(still.digest(), pinned.digest());

    host.set_level("demo-pack", Level::Dev).unwrap();
    let live = host.run_detailed("demo-pack:fit", &context).unwrap();
    assert_eq!(live.level, Level::Dev);
    assert_ne!(live.digest(), pinned.digest());
    assert!(live.content.files()["fit.lua"].starts_with(b"-- edited"));
}

fn edit(root: &Path) {
    fs::write(root.join("fit.lua"), "-- edited\ncommand(\"view:fit\", \"\")\n").unwrap();
}

fn reopen(dir: &Path) -> PackHost {
    let host = PackHost::open(dir, SCHEMA);
    host.offer(&host_set());
    host
}

#[test]
fn a_pack_edited_while_closed_is_held_until_admitted_again() {
    let dir = tempfile::tempdir().unwrap();
    let root = demo_pack(dir.path());
    reopen(dir.path()).install(&root, Level::Conformant).unwrap();
    edit(&root);

    let host = reopen(dir.path());
    assert!(host.rows().is_empty() && host.commands_for(TARGET).is_empty());
    let held = host.listing().held;
    assert_eq!((held.len(), held[0].root.clone()), (1, root.clone()));
    assert!(held[0].why.contains("changed since it was admitted"), "{}", held[0].why);
    // It is still held after another restart, not dropped or let in.
    let host = reopen(dir.path());
    assert_eq!(host.listing().held.len(), 1);

    host.install(&root, Level::Conformant).unwrap();
    assert!(host.listing().held.is_empty());
    assert_eq!(reopen(dir.path()).rows().len(), 1);
}

#[test]
fn changed_grants_are_a_changed_pack() {
    let dir = tempfile::tempdir().unwrap();
    let root = demo_pack(dir.path());
    reopen(dir.path()).install(&root, Level::Conformant).unwrap();
    let wider = MANIFEST.replace("[\"Curation\"]", "[\"Curation\", \"ExternalEffect\"]");
    fs::write(root.join("mod.toml"), wider).unwrap();
    let host = reopen(dir.path());
    assert!(host.rows().is_empty());
    host.forget_held(&root);
    assert!(reopen(dir.path()).listing().held.is_empty());
    assert!(root.join("mod.toml").is_file());
}

#[test]
fn dev_mode_and_a_list_from_before_pins_load_as_they_did() {
    let dir = tempfile::tempdir().unwrap();
    let root = demo_pack(dir.path());
    reopen(dir.path()).install(&root, Level::Dev).unwrap();
    edit(&root);
    let host = reopen(dir.path());
    assert_eq!(host.rows()[0].level, Level::Dev);
    host.unload("demo-pack").unwrap();

    let list = dir.path().join(PACKS_DIR).join("installed.json");
    let old = serde_json::json!([{ "root": root, "level": "conformant" }]);
    fs::write(&list, old.to_string()).unwrap();
    assert_eq!(reopen(dir.path()).rows().len(), 1);
    assert!(fs::read_to_string(&list).unwrap().contains("sha256:"));
    fs::write(root.join("fit.lua"), "-- again\n").unwrap();
    assert_eq!(reopen(dir.path()).listing().held.len(), 1);
}

#[test]
fn a_reload_admits_what_is_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let root = demo_pack(dir.path());
    let host = reopen(dir.path());
    host.install(&root, Level::Conformant).unwrap();
    edit(&root);
    host.reload("demo-pack").unwrap();
    assert_eq!(reopen(dir.path()).rows().len(), 1);
}

#[test]
fn after_a_restart_a_change_leads_back_to_the_exact_pack() {
    let dir = tempfile::tempdir().unwrap();
    let root = demo_pack(dir.path());
    let before = fs::read(root.join("fit.lua")).unwrap();
    let host = reopen(dir.path());
    host.install(&root, Level::Conformant).unwrap();
    let run = host.run_detailed("demo-pack:fit", &CommandContext::new()).unwrap();
    host.record_run(
        &run,
        RunOutcome {
            target: Some("notes".into()),
            changed: vec!["node-7".into()],
            receipt: Some(serde_json::json!({ "revision": 2 })),
        },
    );
    edit(&root);

    let host = reopen(dir.path());
    let runs = host.runs();
    assert_eq!(runs.len(), 1);
    assert_eq!((runs[0].name.as_str(), runs[0].command.as_str()), ("demo-pack", "demo-pack:fit"));
    assert_eq!(host.runs_that_changed("node-7"), runs);
    assert!(host.runs_that_changed("node-8").is_empty());
    assert_eq!(runs[0].receipt.as_ref().unwrap()["revision"], 2);
    let kept = host.kept_pack(&runs[0].digest).unwrap();
    assert_eq!(kept.digest().to_oci(), runs[0].digest);
    assert_eq!(kept.files()["fit.lua"], before);
    let layout = dir.path().join(PACKS_DIR).join("store/oci-layout");
    assert_eq!(fs::read_to_string(layout).unwrap(), r#"{"imageLayoutVersion":"1.0.0"}"#);
}

#[test]
fn old_runs_go_and_take_their_packs_with_them() {
    let dir = tempfile::tempdir().unwrap();
    let root = demo_pack(dir.path());
    let host = PackHost::open_keeping(dir.path(), SCHEMA, 2);
    host.offer(&host_set());
    host.install(&root, Level::Dev).unwrap();
    let mut digests = Vec::new();
    for n in 0..5 {
        fs::write(root.join("fit.lua"), format!("-- {n}\ncommand(\"view:fit\", \"\")\n")).unwrap();
        let run = host.run_detailed("demo-pack:fit", &CommandContext::new()).unwrap();
        host.record_run(&run, RunOutcome::default());
        digests.push(run.digest());
    }
    let named: Vec<_> = host.runs().into_iter().map(|run| run.digest).collect();
    assert_eq!(named, [digests[4].clone(), digests[3].clone()]);
    assert!(host.kept_pack(&digests[0]).is_err());
    assert!(host.kept_pack(&digests[3]).is_ok() && host.kept_pack(&digests[4]).is_ok());
    assert!(host.refusals().is_empty(), "{:?}", host.refusals());
}
