// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Finding and starting the custodian (custody D20, D21): Djinn starts it on
//! demand, detached, so it outlives the resident and Djinn's restarts.
//!
//! The binary is looked for beside Djinn's own executable, then at
//! `custody_wire::place::binary` (macOS: place's signed bundle only, for its
//! signature). There is no PATH search. With no configuration yet, `setup`
//! runs first.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use dramatis_resident::custodian::InstalledCustodian;
use dramatis_resident::startup_vault::{OpenedCustody, Prompt, Waiting};

/// How long a started custodian has to accept a connection.
const READY: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(100);

static FIXTURE: AtomicBool = AtomicBool::new(false);

/// Name a harness custodian's client file (`--custodian`): it is never
/// launched, only used.
#[cfg(feature = "passphrase-fd")]
pub fn use_fixture(path: PathBuf) {
    FIXTURE.store(true, Ordering::SeqCst);
    InstalledCustodian::use_fixture(path);
}

/// Whether this build launches the custodian: not a build that may hold the
/// vault itself, and not one handed a harness custodian.
fn wanted() -> bool {
    !(cfg!(any(feature = "in-process-custody", feature = "passphrase-fd")) || FIXTURE.load(Ordering::SeqCst))
}

/// The custodian's executable, from the places searched in order.
#[must_use]
pub fn find_binary(beside: Option<&Path>, root: Option<&Path>) -> Result<PathBuf, String> {
    let name = if cfg!(windows) { "djinn-custodian.exe" } else { "djinn-custodian" };
    let mut searched = Vec::new();
    if !cfg!(target_os = "macos") {
        searched.extend(beside.map(|dir| dir.join(name)));
    }
    searched.extend(root.map(custody_wire::place::binary));
    searched
        .iter()
        .find(|path| path.is_file())
        .cloned()
        .ok_or_else(|| {
            let looked: Vec<_> = searched.iter().map(|p| p.display().to_string()).collect();
            format!("djinn-custodian was not found (looked at: {})", looked.join(", "))
        })
}

fn reachable(root: &Path) -> bool {
    InstalledCustodian::from_path(&custody_wire::place::client_file(root))
        .and_then(|installed| crate::custodian_unlock::open_client(&installed))
        .is_ok()
}

fn setup(binary: &Path) -> Result<(), String> {
    let done = Command::new(binary)
        .arg("setup")
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .output()
        .map_err(|e| format!("{}: {e}", binary.display()))?;
    if done.status.success() {
        return Ok(());
    }
    Err(format!("`djinn-custodian setup` failed: {}", String::from_utf8_lossy(&done.stderr).trim()))
}

/// Start it detached in `root`. A note comes back when it could not be made
/// to outlive this session.
fn spawn_detached(binary: &Path, log: &Path, root: &Path) -> Result<(std::process::Child, Option<String>), String> {
    // Truncated at each launch: the log holds only the current run's output.
    let log = std::fs::File::create(log).map_err(|e| format!("{}: {e}", log.display()))?;
    let mut command = Command::new(binary);
    command.current_dir(root).stdin(Stdio::null()).stdout(log.try_clone().map_err(|e| e.to_string())?).stderr(log);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW, and
        // CREATE_BREAKAWAY_FROM_JOB (refused where the job forbids it).
        let flags = 0x0000_0008 | 0x0000_0200 | 0x0800_0000;
        match command.creation_flags(flags | 0x0100_0000).spawn() {
            Ok(child) => return Ok((child, None)),
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                let child = command.creation_flags(flags).spawn().map_err(|e| format!("{}: {e}", binary.display()))?;
                return Ok((child, Some("the custodian ends with this session (the job forbids breakaway)".into())));
            }
            Err(e) => return Err(format!("{}: {e}", binary.display())),
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own session: a hangup to Djinn's terminal does not reach it.
        // SAFETY: setsid is async-signal-safe.
        unsafe { command.pre_exec(|| if libc::setsid() == -1 { Err(std::io::Error::last_os_error()) } else { Ok(()) }) };
        command.spawn().map(|child| (child, None)).map_err(|e| format!("{}: {e}", binary.display()))
    }
}

/// Make sure a custodian answers: nothing to do when one does, else find
/// the binary, run `setup` if it has not run, and start it detached. A
/// note comes back when it was started but will not outlive this session.
pub fn ensure_started() -> Result<Option<String>, String> {
    if !wanted() {
        return Ok(None);
    }
    let root = custody_wire::place::root().ok_or("the owner's profile directory is not known")?;
    if reachable(&root) {
        return Ok(None);
    }
    let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_path_buf));
    let binary = find_binary(beside.as_deref(), Some(&root))?;
    let configured = custody_wire::place::config_file(&root).is_file() && custody_wire::place::client_file(&root).is_file();
    if !configured {
        if cfg!(target_os = "macos") {
            return Err("the custodian is not installed; run install-macos.sh".into());
        }
        setup(&binary)?;
    }
    let log = custody_wire::place::log_file(&root);
    let (mut child, note) = spawn_detached(&binary, &log, &root)?;
    let deadline = Instant::now() + READY;
    while Instant::now() < deadline {
        if reachable(&root) {
            return Ok(note);
        }
        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!("djinn-custodian exited ({status}); see {}", log.display()));
        }
        std::thread::sleep(POLL);
    }
    Err(format!("djinn-custodian did not answer within {} s; see {}", READY.as_secs(), log.display()))
}

/// [`dramatis_resident::startup_vault::open_custody`] after the custodian is
/// started. A custodian that could not be started is reported, and the open
/// proceeds to say what it finds.
pub fn open_custody(
    vault_dir: &Path,
    profile: Option<&personae::ProfileId>,
    passphrase_given: bool,
    prompt: &mut dyn Prompt,
    waiting: &mut dyn Waiting,
    sleep: &mut dyn FnMut(Duration),
) -> Result<OpenedCustody, String> {
    let started = ensure_started();
    match &started {
        Err(why) => waiting.emit("custodian-not-started", serde_json::json!({ "reason": why })),
        Ok(Some(note)) => waiting.emit("custodian-ends-with-session", serde_json::json!({ "reason": note })),
        Ok(None) => {}
    }
    dramatis_resident::startup_vault::open_custody(vault_dir, profile, passphrase_given, prompt, waiting, sleep)
        .map_err(|e| match started {
            Err(why) => format!("{e}; the custodian was not started: {why}"),
            Ok(_) => e,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_binary_beside_djinn_wins_then_place_and_never_the_path() {
        let (beside, root) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let name = if cfg!(windows) { "djinn-custodian.exe" } else { "djinn-custodian" };
        let placed = custody_wire::place::binary(root.path());
        std::fs::create_dir_all(placed.parent().unwrap()).unwrap();
        std::fs::write(&placed, b"x").unwrap();
        if cfg!(target_os = "macos") {
            assert_eq!(find_binary(Some(beside.path()), Some(root.path())).unwrap(), placed);
            return;
        }
        assert_eq!(find_binary(Some(beside.path()), Some(root.path())).unwrap(), placed);
        std::fs::write(beside.path().join(name), b"x").unwrap();
        assert_eq!(find_binary(Some(beside.path()), Some(root.path())).unwrap(), beside.path().join(name));
        let missing = tempfile::tempdir().unwrap();
        let why = find_binary(Some(missing.path()), None).unwrap_err();
        assert!(why.contains("was not found"), "{why}");
    }
}
