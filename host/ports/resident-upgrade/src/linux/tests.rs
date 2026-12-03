// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! The owner's file steps on a real filesystem, with this host's own
//! executables standing in for resident builds.

use std::process::Command;
use std::time::{Duration, Instant};

use super::*;

fn elf() -> Vec<u8> {
    fs::read("/usr/bin/true").unwrap()
}

fn installed() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join("djinn");
    fs::write(&binary, elf()).unwrap();
    (dir, binary)
}

#[test]
fn stage_keep_swap_and_restore_move_whole_files() {
    let (_dir, binary) = installed();
    let original = fs::read(&binary).unwrap();
    let mut package = elf();
    package.extend_from_slice(b"candidate");
    owner::stage(&binary, &mut package.as_slice()).unwrap();
    assert_eq!(fs::read(owner::candidate(&binary)).unwrap(), package);
    let mode = fs::metadata(owner::candidate(&binary)).unwrap().mode();
    assert_eq!(mode & 0o777, 0o755);
    owner::keep(&binary).unwrap();
    owner::swap(&binary).unwrap();
    assert_eq!(fs::read(&binary).unwrap(), package);
    assert!(!owner::candidate(&binary).exists());
    owner::restore(&binary).unwrap();
    assert_eq!(fs::read(&binary).unwrap(), original);
    assert_eq!(fs::read(owner::rollback(&binary)).unwrap(), original);
    assert!(!owner::previous(&binary).exists());
    owner::promote(&binary).unwrap();
    assert_eq!(fs::read(owner::previous(&binary)).unwrap(), original);
    assert!(!owner::rollback(&binary).exists());
    // The second keep leaves the previous binary alone until it is promoted.
    fs::remove_file(&binary).unwrap();
    fs::write(&binary, &package).unwrap();
    owner::keep(&binary).unwrap();
    assert_eq!(fs::read(owner::previous(&binary)).unwrap(), original);
    owner::forget(&binary).unwrap();
    assert!(!owner::rollback(&binary).exists());
    assert_eq!(fs::read(owner::previous(&binary)).unwrap(), original);
    owner::keep(&binary).unwrap();
    owner::promote(&binary).unwrap();
    assert_eq!(fs::read(owner::previous(&binary)).unwrap(), package);
}

#[test]
fn a_package_for_another_architecture_or_none_is_refused() {
    let (_dir, binary) = installed();
    let mut other = elf();
    other[18] ^= 0xff;
    for package in [
        b"#!/bin/sh\necho not a binary\n".to_vec(),
        other,
        b"short".to_vec(),
    ] {
        assert!(owner::stage(&binary, &mut package.as_slice()).is_err());
        assert!(!owner::candidate(&binary).exists());
    }
}

#[test]
fn discard_removes_a_staged_candidate() {
    let (_dir, binary) = installed();
    owner::stage(&binary, &mut elf().as_slice()).unwrap();
    owner::discard(&binary).unwrap();
    assert!(!owner::candidate(&binary).exists());
    owner::discard(&binary).unwrap();
}

#[test]
fn run_feeds_input_and_stops_at_its_limit() {
    let mut cat = Command::new("cat");
    cat.env_clear();
    let output = run(cat, Some(&mut &b"fed"[..]), Duration::from_secs(10)).unwrap();
    assert_eq!(output.stdout, b"fed");
    let mut sleep = Command::new("sleep");
    sleep.arg("30");
    let started = Instant::now();
    assert!(run(sleep, None, Duration::from_millis(200)).is_err());
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn the_platform_refuses_a_linked_binary_and_one_outside_the_home() {
    let user = String::from_utf8(Command::new("id").arg("-un").output().unwrap().stdout).unwrap();
    let owner = Owner::lookup(user.trim()).unwrap();
    let dir = tempfile::tempdir_in(&owner.home).unwrap();
    let real = dir.path().join("real");
    fs::write(&real, elf()).unwrap();
    let link = dir.path().join("djinn");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let config = |binary: &Path| Config {
        owner: owner.name.clone(),
        unit: "djinn.service".into(),
        binary: binary.to_path_buf(),
        baseline_sha256: "0".repeat(64),
        baseline_version: "0.0.2".into(),
    };
    assert!(Linux::new(&config(&real), PathBuf::from("/bin/true")).is_ok());
    assert!(Linux::new(&config(&link), PathBuf::from("/bin/true")).is_err());
    let (_outside, binary) = installed();
    if !binary.starts_with(&owner.home) {
        assert!(Linux::new(&config(&binary), PathBuf::from("/bin/true")).is_err());
    }
}

/// The probe against this account's installed resident, read-only: run by
/// name on a host where the owner runs the resident (`--ignored`).
#[test]
#[ignore = "reads the installed resident of the account running it"]
fn the_installed_resident_probes_healthy() {
    let user = String::from_utf8(Command::new("id").arg("-un").output().unwrap().stdout).unwrap();
    let owner = Owner::lookup(user.trim()).unwrap();
    let binary = owner.home.join(".local/share/djinn/bin/djinn");
    let config = Config {
        owner: owner.name.clone(),
        unit: "djinn.service".into(),
        binary,
        baseline_sha256: "0".repeat(64),
        baseline_version: "0.0.2".into(),
    };
    let platform = Linux::new(&config, PathBuf::from("/bin/true")).unwrap();
    let probe = platform.probe().unwrap();
    println!("probe: pid {} version {:?}", probe.pid, probe.version);
    println!("installed sha256 {}", platform.installed_digest().unwrap());
}

/// The owner's command spawns with the uid and gid set (here the running
/// account's own, which needs no privilege). A hook clearing groups after
/// std's uid change is refused with EPERM, which is how the root-run adapter
/// first failed on T-PC.
#[test]
fn an_owner_command_spawns_under_the_owners_ids() {
    let user = String::from_utf8(Command::new("id").arg("-un").output().unwrap().stdout).unwrap();
    let owner = Owner::lookup(user.trim()).unwrap();
    let mut id = owner_command(&owner, "id", true);
    id.args(["-u"]);
    let output = run(id, None, Duration::from_secs(10)).unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout).trim(),
        owner.uid.to_string()
    );
}

/// An agent that replies at all answers, a refusal from a locked vault's
/// agent included (D48); one that cannot be reached does not.
#[test]
fn any_agent_reply_counts_as_answering() {
    assert!(agent_answered(Some(0)));
    assert!(agent_answered(Some(1)));
    for code in [Some(2), Some(127), None] {
        assert!(!agent_answered(code), "{code:?}");
    }
}
