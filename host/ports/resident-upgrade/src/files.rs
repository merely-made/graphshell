// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! The file steps every arm shares, in a working directory beside the
//! binary, so every rename stays on one volume and replaces whole files.
//! Each arm stages the candidate itself, since what makes a package an
//! executable for the installed machine differs by platform.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::{Result, refuse, sync_dir};

/// Luggage's own artifact limit.
pub const MAX_BINARY: u64 = 128 * 1024 * 1024;

pub fn workdir(binary: &Path) -> PathBuf {
    binary.with_file_name(".djinn-upgrade")
}

/// The staged candidate; on Windows it keeps the `.exe` a program needs.
pub fn candidate(binary: &Path) -> PathBuf {
    workdir(binary).join(format!("candidate{}", std::env::consts::EXE_SUFFIX))
}

pub fn previous(binary: &Path) -> PathBuf {
    workdir(binary).join(format!("previous{}", std::env::consts::EXE_SUFFIX))
}

/// The resident an install in progress would roll back to. It becomes
/// [`previous`] only once the install is healthy.
pub fn rollback(binary: &Path) -> PathBuf {
    workdir(binary).join(format!("rollback{}", std::env::consts::EXE_SUFFIX))
}

/// SHA-256 of everything `input` yields, lowercase hex.
pub fn sha256(input: &mut dyn Read) -> Result<String> {
    let mut hasher = Sha256::new();
    let mut block = vec![0; 1 << 20];
    loop {
        match input.read(&mut block)? {
            0 => break,
            read => hasher.update(&block[..read]),
        }
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

fn parent(binary: &Path) -> Result<&Path> {
    binary
        .parent()
        .ok_or(refuse!("the binary has no directory"))
}

fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// Keep the installed binary to roll back to (a hard link).
pub fn keep(binary: &Path) -> Result<()> {
    let rollback = rollback(binary);
    remove(&rollback)?;
    fs::hard_link(binary, &rollback)?;
    sync_dir(&workdir(binary))
}

/// Make the binary kept for rollback the previous one, replacing it whole.
pub fn promote(binary: &Path) -> Result<()> {
    fs::rename(rollback(binary), previous(binary))?;
    sync_dir(&workdir(binary))
}

/// Remove the binary kept for rollback, leaving the previous one.
pub fn forget(binary: &Path) -> Result<()> {
    remove(&rollback(binary))
}

/// Put the candidate in the binary's place.
pub fn swap(binary: &Path) -> Result<()> {
    fs::rename(candidate(binary), binary)?;
    sync_dir(parent(binary)?)
}

/// Put the binary kept for rollback back in the binary's place, keeping it.
pub fn restore(binary: &Path) -> Result<()> {
    let restoring = workdir(binary).join("restore.tmp");
    let _ = fs::remove_file(&restoring);
    fs::hard_link(rollback(binary), &restoring)?;
    fs::rename(&restoring, binary)?;
    sync_dir(parent(binary)?)
}

/// Remove a staged candidate.
pub fn discard(binary: &Path) -> Result<()> {
    for path in [candidate(binary), workdir(binary).join("candidate.tmp")] {
        remove(&path)?;
    }
    Ok(())
}
