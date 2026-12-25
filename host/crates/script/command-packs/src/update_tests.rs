use std::fs;
use std::path::{Path, PathBuf};

use hest::EffectClass;
use hest::menu::{Command, CommandSet};

use crate::{
    CommandContext, Ed25519Keypair, Level, PACK_RELEASE_FILE, PACKS_DIR, PackHost, PackRow,
    UpdatePolicy, Version, sign_pack,
};

const FIRST: &str = "view:fit";
const SECOND: &str = "view:reset";

/// Write the pack folder as an author would, and sign it unless `seed` is 0.
fn publish(root: &Path, version: &str, runs: &str, classes: &str, seed: u8) {
    let manifest = format!(
        r#"abi = 1
mod_id = "tidy"
mod_type = "lua"

[grants]
classes = [{classes}]

[[contributes]]
kind = "command"
id = "tidy:go"
label = "Tidy"
effect = "Curation"
source = "go.lua"
"#
    );
    fs::create_dir_all(root).unwrap();
    fs::write(root.join("mod.toml"), manifest).unwrap();
    fs::write(root.join("go.lua"), format!("command(\"{runs}\", \"\")\n")).unwrap();
    let release = root.join(PACK_RELEASE_FILE);
    if seed == 0 {
        let _ = fs::remove_file(release);
        return;
    }
    let version = Version::parse(version).unwrap();
    sign_pack(root, version, "MIT", &Ed25519Keypair::from_seed([seed; 32])).unwrap();
}

struct Desk {
    dir: tempfile::TempDir,
    root: PathBuf,
}

impl Desk {
    /// Version 1.0.0 by author 1, let in by the person.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join(PACKS_DIR).join("tidy");
        publish(&root, "1.0.0", FIRST, "\"Curation\"", 1);
        let desk = Self { dir, root };
        desk.open().install(&desk.root, Level::Conformant).unwrap();
        desk
    }

    fn open(&self) -> PackHost {
        let host = PackHost::open(self.dir.path(), "test.pack/v1");
        let mut set = CommandSet::new();
        for id in [FIRST, SECOND] {
            set.register(Command::new(id, id, "host", EffectClass::Curation));
        }
        host.offer(&set);
        host
    }
}

fn ran(host: &PackHost) -> String {
    host.run("tidy:go", &CommandContext::new()).unwrap()[0].id.clone()
}

fn row(host: &PackHost) -> PackRow {
    host.rows().remove(0)
}

fn version(host: &PackHost) -> String {
    row(host).release.unwrap().version.to_string()
}

#[test]
fn the_same_authors_newer_release_applies_and_can_be_undone() {
    let desk = Desk::new();
    publish(&desk.root, "1.1.0", SECOND, "\"Curation\"", 1);
    let host = desk.open();
    assert_eq!((ran(&host).as_str(), version(&host).as_str()), (SECOND, "1.1.0"));
    assert_eq!(row(&host).previous.as_deref(), Some("1.0.0"));

    host.go_back("tidy").unwrap();
    assert_eq!((ran(&host).as_str(), version(&host).as_str()), (FIRST, "1.0.0"));
    drop(host);

    // It stays back after a restart, and the newer one is only offered.
    let host = desk.open();
    assert_eq!(ran(&host), FIRST);
    assert!(row(&host).update.unwrap().why.contains("went back"));
    host.accept_update("tidy").unwrap();
    assert_eq!(ran(&host), SECOND);
    drop(host);

    // A later release is not the one that was declined.
    let host = desk.open();
    host.go_back("tidy").unwrap();
    publish(&desk.root, "1.2.0", SECOND, "\"Curation\", \"Curation\"", 1);
    assert_eq!(host.check_updates(), ["tidy"]);
    assert_eq!(version(&host), "1.2.0");
}

#[test]
fn an_update_asking_for_more_waits_while_the_old_version_runs() {
    let desk = Desk::new();
    let host = desk.open();
    publish(&desk.root, "1.1.0", SECOND, "\"Curation\", \"ExternalEffect\"", 1);
    // Reloading does not take the new permission either.
    host.reload("tidy").unwrap();
    assert_eq!(ran(&host), FIRST);
    drop(host);

    let host = desk.open();
    assert_eq!(ran(&host), FIRST);
    let update = row(&host).update.unwrap();
    assert_eq!(update.added, ["ExternalEffect"]);
    assert_eq!(update.release.version.to_string(), "1.1.0");
    // What is accepted is what was shown.
    publish(&desk.root, "1.1.0", FIRST, "\"Curation\", \"DomainTruth\"", 1);
    assert!(host.accept_update("tidy").is_err());
    assert_eq!(ran(&host), FIRST);
    publish(&desk.root, "1.1.0", SECOND, "\"Curation\", \"ExternalEffect\"", 1);
    host.check_updates();
    host.accept_update("tidy").unwrap();
    assert_eq!(ran(&host), SECOND);
    assert!(row(&host).grants.contains("ExternalEffect"));
}

#[test]
fn a_stranger_or_an_unsigned_edit_is_held() {
    for seed in [2, 0] {
        let desk = Desk::new();
        publish(&desk.root, "9.0.0", SECOND, "\"Curation\"", seed);
        let host = desk.open();
        assert!(host.rows().is_empty(), "author {seed}");
        assert!(host.listing().held[0].why.contains("changed"));
        // The person can still let it in.
        host.install(&desk.root, Level::Conformant).unwrap();
        assert_eq!(ran(&host), SECOND);
    }
}

#[test]
fn a_signature_added_to_a_pack_already_let_in_gives_no_say_over_updates() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join(PACKS_DIR).join("tidy");
    publish(&root, "1.0.0", FIRST, "\"Curation\"", 0);
    let desk = Desk { dir, root };
    desk.open().install(&desk.root, Level::Conformant).unwrap();
    publish(&desk.root, "1.0.0", FIRST, "\"Curation\"", 2);
    assert_eq!(row(&desk.open()).release, None);
    publish(&desk.root, "1.1.0", SECOND, "\"Curation\"", 2);
    assert!(desk.open().rows().is_empty());
}

#[test]
fn an_older_release_waits_and_the_setting_is_kept() {
    let desk = Desk::new();
    let host = desk.open();
    publish(&desk.root, "0.9.0", SECOND, "\"Curation\"", 1);
    assert!(host.check_updates().is_empty());
    assert!(row(&host).update.unwrap().why.contains("not newer"));

    publish(&desk.root, "1.1.0", SECOND, "\"Curation\"", 1);
    host.set_update_policy(UpdatePolicy::Ask).unwrap();
    assert!(row(&host).update.is_some());
    host.set_update_policy(UpdatePolicy::Never).unwrap();
    drop(host);
    let host = desk.open();
    assert_eq!(host.update_policy(), UpdatePolicy::Never);
    assert_eq!((ran(&host).as_str(), row(&host).update), (FIRST, None));
    host.set_update_policy(UpdatePolicy::Apply).unwrap();
    assert_eq!(ran(&host), SECOND);
}

#[test]
fn a_damaged_kept_copy_is_not_run() {
    let desk = Desk::new();
    let store = desk.dir.path().join(PACKS_DIR).join("store/blobs/sha256");
    for blob in fs::read_dir(store).unwrap().flatten() {
        fs::write(blob.path(), "changed").unwrap();
    }
    publish(&desk.root, "1.1.0", SECOND, "\"Curation\", \"DomainTruth\"", 1);
    let host = desk.open();
    assert!(host.rows().is_empty());
    assert_eq!(host.listing().held.len(), 1);
}

#[test]
fn a_paused_pack_runs_nothing_and_stays_paused_through_a_restart_and_an_update() {
    let desk = Desk::new();
    let host = desk.open();
    host.set_paused("tidy", true).unwrap();
    drop(host);

    publish(&desk.root, "1.1.0", SECOND, "\"Curation\"", 1);
    let host = desk.open();
    assert_eq!(version(&host), "1.1.0");
    assert!(row(&host).paused);
    assert!(host.commands_for("host").iter().all(|command| command.id != "tidy:go"));
    let refusal = host.run("tidy:go", &CommandContext::new()).unwrap_err();
    assert!(refusal.contains("paused"), "{refusal}");

    host.set_paused("tidy", false).unwrap();
    assert_eq!(ran(&host), SECOND);
}

#[test]
fn a_saved_run_can_be_marked_and_the_mark_is_kept() {
    let desk = Desk::new();
    let host = desk.open();
    let run = host.run_detailed("tidy:go", &CommandContext::new()).unwrap();
    host.record_run(&run, crate::RunOutcome::default());
    host.edit_runs(|run| {
        run.receipt = Some(serde_json::json!({ "undone_at": 1 }));
        true
    })
    .unwrap();
    drop(host);
    assert_eq!(desk.open().runs()[0].receipt.as_ref().unwrap()["undone_at"], 1);
}
