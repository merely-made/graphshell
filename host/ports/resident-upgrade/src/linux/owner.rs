// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! The file steps, run as the owner (`djinn-resident-upgrade owner STEP
//! BINARY`) in a working directory beside the binary, so every rename stays
//! on one filesystem and is atomic. Staging is Linux's own (an ELF for the
//! installed machine); the rest are the shared [`crate::files`] steps.

use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

use crate::{Result, refuse, sync_dir};

pub use crate::files::{
    MAX_BINARY, candidate, discard, forget, keep, previous, promote, restore, rollback, swap,
    workdir,
};

/// Read an ELF header: class, data encoding and machine must match the
/// installed binary's.
fn same_architecture(installed: &[u8; 20], header: &[u8; 20]) -> bool {
    &header[..4] == b"\x7fELF"
        && header[4..6] == installed[4..6]
        && header[18..20] == installed[18..20]
}

/// Write the candidate from `input`, refusing another architecture or more
/// than [`MAX_BINARY`] bytes.
pub fn stage(binary: &Path, input: &mut dyn Read) -> Result<()> {
    let dir = workdir(binary);
    match fs::create_dir(&dir) {
        Ok(()) => fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?,
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {},
        Err(error) => return Err(error.into()),
    }
    if !fs::symlink_metadata(&dir)?.is_dir() {
        return Err(refuse!("{} is not a directory", dir.display()));
    }
    let mut installed = [0; 20];
    fs::File::open(binary)?.read_exact(&mut installed)?;
    let mut header = [0; 20];
    input
        .read_exact(&mut header)
        .map_err(|_| refuse!("the package is shorter than an ELF header"))?;
    if !same_architecture(&installed, &header) {
        return Err(refuse!(
            "the package is not an ELF binary for the installed architecture"
        ));
    }
    let temp = dir.join("candidate.tmp");
    let _ = fs::remove_file(&temp);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o700)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&temp)?;
    file.write_all(&header)?;
    let copied = io::copy(&mut input.take(MAX_BINARY), &mut file)?;
    if copied + 20 > MAX_BINARY || input.read(&mut [0])? != 0 {
        drop(file);
        let _ = fs::remove_file(&temp);
        return Err(refuse!("the package exceeds {MAX_BINARY} bytes"));
    }
    file.set_permissions(fs::Permissions::from_mode(0o755))?;
    file.sync_all()?;
    fs::rename(&temp, candidate(binary))?;
    sync_dir(&dir)
}

/// Run one owner step by name.
pub fn run(step: &str, binary: &Path) -> Result<()> {
    if !binary.is_absolute() {
        return Err(refuse!("the binary path must be absolute"));
    }
    match step {
        "stage" => stage(binary, &mut io::stdin().lock()),
        "keep" => keep(binary),
        "swap" => swap(binary),
        "restore" => restore(binary),
        "discard" => discard(binary),
        "promote" => promote(binary),
        "forget" => forget(binary),
        other => Err(refuse!("unknown owner step {other:?}")),
    }
}
