// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! Reading a Windows executable's PE headers: which machine it is for, and
//! whether a running process's mapped image is a given file. A path cannot
//! say that: Windows keeps a process's launch path and the mapped file's
//! name through a replaced hard link, so a stale process still reads as
//! the new file by name. Its headers carry the link time of its build.

use std::fs;
use std::io::Read;
use std::path::Path;

use crate::Result;

/// How much of an image is read as its headers: a page, which holds them.
pub const HEADER: usize = 4096;
const EXECUTABLE_IMAGE: u16 = 0x0002;
const DLL: u16 = 0x2000;

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// Where the `PE\0\0` signature starts, when `bytes` begins an image.
fn pe_offset(bytes: &[u8]) -> Option<usize> {
    if bytes.get(..2) != Some(b"MZ") {
        return None;
    }
    let offset = u32_at(bytes, 0x3c)? as usize;
    (bytes.get(offset..offset + 4) == Some(b"PE\0\0")).then_some(offset)
}

/// The first [`HEADER`] bytes of a file, or all of a shorter one.
pub fn head(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(HEADER);
    fs::File::open(path)?
        .take(HEADER as u64)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Whether `candidate` heads an executable (not a library) for the machine
/// `installed` is built for.
pub fn same_machine(installed: &[u8], candidate: &[u8]) -> bool {
    let machine = |bytes: &[u8]| {
        let offset = pe_offset(bytes)?;
        let characteristics = u16_at(bytes, offset + 22)?;
        let executable = characteristics & EXECUTABLE_IMAGE != 0 && characteristics & DLL == 0;
        executable.then(|| u16_at(bytes, offset + 4)).flatten()
    };
    matches!((machine(installed), machine(candidate)), (Some(a), Some(b)) if a == b)
}

/// Whether `mapped`, a process's image headers as read from its memory, are
/// the headers of `file`. They must agree across the file's headers but for
/// the image base, which the loader rewrites with the address it chose.
pub fn same_image(file: &[u8], mapped: &[u8]) -> bool {
    let Some(offset) = pe_offset(file) else {
        return false;
    };
    let optional = offset + 24;
    let base = match u16_at(file, optional) {
        Some(0x20b) => optional + 24..optional + 32,
        Some(0x10b) => optional + 28..optional + 32,
        _ => return false,
    };
    let Some(size) = u32_at(file, optional + 60) else {
        return false;
    };
    let size = (size as usize).min(HEADER);
    if size < base.end || file.len() < size || mapped.len() < size {
        return false;
    }
    (0..size).all(|i| base.contains(&i) || file[i] == mapped[i])
}
