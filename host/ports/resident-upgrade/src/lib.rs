// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The installed Djinn resident's upgrade adapter (Graphshell long-runs L5,
//! D40). Luggage's receiver verifies a signed release and then asks this
//! adapter two things: `running-version`, and `install VERSION` with the
//! verified binary on stdin. The receiver then requires `running-version` to
//! equal VERSION, so `Applied` means the new binary reported its version.
//!
//! The transaction is the same on every platform: refuse a candidate whose
//! own `--version` is not VERSION, keep the installed binary to roll back to,
//! journal the swap, swap, restart, and accept only a health check (the
//! service running the installed binary, its status reporting VERSION, the
//! owner's agent answering, and nothing lost that the resident before it had
//! open, when both report their services: D59, D73). Any failure restores the
//! installed binary and health-checks it; a journal left by an interrupted
//! swap is rolled back on the next call. Only a healthy install replaces the
//! kept previous binary. A [`Platform`] supplies the steps; Linux's is
//! `linux`, Windows' is `windows` (D34).

// Every fallible step returns this crate's `Error`, whose message is the
// refusal the receiver logs; a per-function `# Errors` would repeat it.
#![allow(clippy::missing_errors_doc)]

use std::fmt;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub mod child;
pub mod files;
#[cfg(target_os = "linux")]
pub mod linux;
pub mod status;
#[cfg(windows)]
pub mod windows;

pub type Result<T> = std::result::Result<T, Error>;

/// Why a step refused or failed, said once for the receiver's log.
#[derive(Debug)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        Self(error.to_string())
    }
}

/// Build an [`Error`] from a format string.
#[macro_export]
macro_rules! refuse {
    ($($arg:tt)*) => { $crate::Error(format!($($arg)*)) };
}

/// The binary the resident ran before any recorded release: its digest and
/// the version it stands for, since it reports none itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Baseline {
    pub sha256: String,
    pub version: String,
}

/// What a healthy running resident told the probe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Probe {
    /// The service's main process.
    pub pid: u32,
    /// The version its status reports; `None` from a resident built before
    /// it reported one.
    pub version: Option<String>,
    /// Its status says the vault is locked. A restart would wait at the
    /// unlock prompt, so `install` refuses (D48); `running-version` reads.
    pub locked: bool,
    /// The services its status reports; `None` from a resident built before
    /// it reported them.
    pub services: Option<status::Services>,
}

/// What a healthy install did with the two residents' services.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServicesCheck {
    /// Both reported, and nothing open before is missing.
    Compared,
    /// The resident before the install reported none.
    NoneBefore,
    /// The new resident reports none.
    NoneAfter,
}

impl fmt::Display for ServicesCheck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Compared => "services compared: nothing open before the install is missing",
            Self::NoneBefore => {
                "services were not compared: the resident before the install reports none"
            },
            Self::NoneAfter => "services were not compared: the new resident reports none",
        })
    }
}

/// One platform's steps. Every step either completes or returns an error;
/// [`Upgrade`] decides what follows.
pub trait Platform {
    /// SHA-256 of the installed binary, lowercase hex.
    fn installed_digest(&self) -> Result<String>;
    /// SHA-256 of the kept previous binary, `None` when there is none.
    fn previous_digest(&self) -> Result<Option<String>>;
    /// The running service, healthy: running the installed binary, its
    /// status ready, the owner's agent answering. An error otherwise.
    fn probe(&self) -> Result<Probe>;
    /// Write the candidate beside the installed binary; its SHA-256.
    fn stage(&self, candidate: &mut dyn Read) -> Result<String>;
    /// The staged candidate's own `--version`.
    fn candidate_version(&self) -> Result<String>;
    /// SHA-256 of the binary kept to roll back to, `None` when there is none.
    fn rollback_digest(&self) -> Result<Option<String>>;
    /// Keep the installed binary to roll back to.
    fn keep_rollback(&self) -> Result<()>;
    /// Make the binary kept for rollback the previous one, atomically.
    fn promote(&self) -> Result<()>;
    /// Remove the binary kept for rollback, if any.
    fn forget_rollback(&self);
    /// Replace the installed binary with the candidate, atomically.
    fn swap(&self) -> Result<()>;
    /// Replace the installed binary with the one kept for rollback, atomically.
    fn restore(&self) -> Result<()>;
    /// Remove a staged candidate, if any.
    fn discard_candidate(&self);
    /// Restart the service from the installed binary.
    fn restart(&self) -> Result<()>;
    /// Wait between health probes.
    fn pause(&self, interval: Duration);
}

/// How long a restarted resident gets to become healthy.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    pub attempts: u32,
    pub interval: Duration,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            attempts: 120,
            interval: Duration::from_millis(500),
        }
    }
}

/// The record of a swap in progress, kept by the adapter where only the
/// administrator writes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    pub previous_sha256: String,
    pub previous_version: String,
    pub version: String,
}

/// The adapter's own state directory: the journal of a swap in progress.
pub struct Journal {
    dir: PathBuf,
}

impl Journal {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    fn path(&self) -> PathBuf {
        self.dir.join("pending.json")
    }

    pub fn read(&self) -> Result<Option<Pending>> {
        match fs::read(self.path()) {
            Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    pub fn write(&self, pending: &Pending) -> Result<()> {
        let temp = self.dir.join("pending.json.tmp");
        let mut file = fs::File::create(&temp)?;
        file.write_all(&serde_json::to_vec(pending)?)?;
        file.sync_all()?;
        fs::rename(&temp, self.path())?;
        sync_dir(&self.dir)
    }

    pub fn clear(&self) -> Result<()> {
        match fs::remove_file(self.path()) {
            Ok(()) => sync_dir(&self.dir),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
    }
}

/// Make a directory's entries durable (a no-op where directories cannot be
/// opened for syncing).
pub fn sync_dir(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    fs::File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// A version as Luggage's manifest and the resident's status write it.
pub fn is_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 64
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && version.split('.').count() >= 3
}

/// The transaction over one platform.
pub struct Upgrade<P> {
    pub platform: P,
    pub journal: Journal,
    pub baseline: Baseline,
    pub pace: Pace,
}

impl<P: Platform> Upgrade<P> {
    /// The running resident's version: what its status reports, or the
    /// baseline's when it runs the baseline binary and reports none.
    fn resolve(&self, probe: &Probe) -> Result<String> {
        if let Some(version) = &probe.version {
            return Ok(version.clone());
        }
        let installed = self.platform.installed_digest()?;
        if installed == self.baseline.sha256 {
            return Ok(self.baseline.version.clone());
        }
        Err(refuse!(
            "the running resident reports no version and is not the baseline binary"
        ))
    }

    /// Wait for the restarted resident to run healthy at `expected`, the
    /// same process across two probes, with every service open in `before`
    /// open again when both report them.
    fn healthy(
        &self,
        expected: &str,
        before: Option<&status::Services>,
    ) -> Result<ServicesCheck> {
        let mut last = refuse!("the resident was not probed");
        let mut seen = None;
        for _ in 0..self.pace.attempts {
            match self.platform.probe().and_then(|probe| {
                let version = self.resolve(&probe)?;
                if version != expected {
                    return Err(refuse!("the resident reports {version}, not {expected}"));
                }
                let check = match (before, &probe.services) {
                    (None, _) => ServicesCheck::NoneBefore,
                    (Some(_), None) => ServicesCheck::NoneAfter,
                    (Some(before), Some(now)) => {
                        let lost = before.lost(now);
                        if !lost.is_empty() {
                            return Err(refuse!(
                                "the resident lost services: {}",
                                lost.join(", ")
                            ));
                        }
                        ServicesCheck::Compared
                    },
                };
                Ok((probe.pid, check))
            }) {
                Ok((pid, check)) if seen == Some(pid) => return Ok(check),
                Ok((pid, _)) => seen = Some(pid),
                Err(error) => {
                    seen = None;
                    last = error;
                },
            }
            self.platform.pause(self.pace.interval);
        }
        Err(refuse!("the resident did not become healthy: {last}"))
    }

    /// Finish what the journal says is in progress: roll the swap back, or,
    /// when the old binary was already made the previous one (which follows
    /// only a healthy install), accept it. Whether it rolled back.
    pub fn recover(&self) -> Result<bool> {
        let Some(pending) = self.journal.read()? else {
            return Ok(false);
        };
        let old = Some(pending.previous_sha256.as_str());
        let kept = self.platform.rollback_digest()?;
        if kept.is_none() && self.platform.previous_digest()?.as_deref() == old {
            self.healthy(&pending.version, None)?;
            self.journal.clear()?;
            return Ok(false);
        }
        if kept.as_deref() != old {
            return Err(refuse!(
                "the resident kept for rollback failed verification; not restoring it"
            ));
        }
        self.platform.restore()?;
        self.platform.restart()?;
        self.healthy(&pending.previous_version, None)?;
        self.journal.clear()?;
        self.platform.forget_rollback();
        Ok(true)
    }

    /// `running-version`.
    pub fn running_version(&self) -> Result<String> {
        self.recover()?;
        let probe = self.platform.probe()?;
        self.resolve(&probe)
    }

    /// `install VERSION`, the verified binary in `candidate`.
    pub fn install(&self, version: &str, candidate: &mut dyn Read) -> Result<ServicesCheck> {
        if !is_version(version) {
            return Err(refuse!("{version:?} is not a release version"));
        }
        self.recover()?;
        let probe = self.platform.probe()?;
        if probe.locked {
            return Err(refuse!(
                "the resident's vault is locked; unlock it in Djinn, then send the release again"
            ));
        }
        let running = self.resolve(&probe)?;
        let installed = self.platform.installed_digest()?;
        let result = self.stage_checked(version, candidate, &installed);
        if let Err(error) = result {
            self.platform.discard_candidate();
            return Err(error);
        }
        let kept =
            self.platform
                .keep_rollback()
                .and_then(|()| match self.platform.rollback_digest()? {
                    Some(rollback) if rollback == installed => Ok(()),
                    _ => Err(refuse!(
                        "the resident kept for rollback differs from the installed one"
                    )),
                });
        if let Err(error) = kept {
            self.platform.discard_candidate();
            self.platform.forget_rollback();
            return Err(error);
        }
        self.journal.write(&Pending {
            previous_sha256: installed,
            previous_version: running,
            version: version.to_owned(),
        })?;
        let applied = self
            .platform
            .swap()
            .and_then(|()| self.platform.restart())
            .and_then(|()| self.healthy(version, probe.services.as_ref()))
            .and_then(|check| self.platform.promote().map(|()| check));
        match applied {
            Ok(check) => self.journal.clear().map(|()| check),
            Err(error) => {
                self.platform.discard_candidate();
                match self.recover() {
                    Ok(true) => Err(refuse!("{error}; the previous resident was restored")),
                    Ok(false) => Err(refuse!("{error}; the new resident is running")),
                    Err(rollback) => Err(refuse!("{error}; rollback failed: {rollback}")),
                }
            },
        }
    }

    fn stage_checked(
        &self,
        version: &str,
        candidate: &mut dyn Read,
        installed: &str,
    ) -> Result<()> {
        let staged = self.platform.stage(candidate)?;
        if staged == installed {
            return Err(refuse!("the package is the installed binary"));
        }
        let reported = self.platform.candidate_version()?;
        if reported != version {
            return Err(refuse!(
                "the package reports version {reported}, not {version}"
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
