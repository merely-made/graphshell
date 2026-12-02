// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! The few Win32 queries the Windows arm needs: which processes were
//! launched from a path, what each one's image headers are in memory, its
//! parent, waiting for or ending it, the program data folder and whether
//! this process is elevated. Each call opens and closes its own handles.

#![allow(unsafe_code)]

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    CloseHandle, HANDLE, HMODULE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::ProcessStatus::K32EnumProcessModules;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    PROCESS_TERMINATE, PROCESS_VM_READ, QueryFullProcessImageNameW, TerminateProcess,
    WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{FOLDERID_ProgramData, SHGetKnownFolderPath};

use crate::{Result, refuse};

/// A handle closed when dropped.
struct Owned(HANDLE);

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the handle was returned open by the call that made it and
        // is closed once, here.
        unsafe { CloseHandle(self.0) };
    }
}

fn open(pid: u32, access: u32) -> Result<Owned> {
    // SAFETY: OpenProcess takes plain values and returns null on failure.
    let handle = unsafe { OpenProcess(access, 0, pid) };
    if handle.is_null() {
        return Err(refuse!(
            "process {pid} cannot be opened: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(Owned(handle))
}

/// One running process, from a system snapshot.
#[derive(Clone, Debug)]
pub struct Entry {
    pub pid: u32,
    pub parent: u32,
    /// The image's file name, as the snapshot records it.
    pub name: String,
}

pub fn snapshot() -> Result<Vec<Entry>> {
    // SAFETY: a snapshot of every process; checked against the failure value.
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error().into());
    }
    let snap = Owned(snap);
    // SAFETY: PROCESSENTRY32W is plain data; zero is a valid value of it.
    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
    let mut entries = Vec::new();
    // SAFETY: `entry` is sized as the calls require and outlives them.
    let mut more = unsafe { Process32FirstW(snap.0, &mut entry) } != 0;
    while more {
        let len = entry.szExeFile.iter().position(|&c| c == 0).unwrap_or(entry.szExeFile.len());
        entries.push(Entry {
            pid: entry.th32ProcessID,
            parent: entry.th32ParentProcessID,
            name: String::from_utf16_lossy(&entry.szExeFile[..len]),
        });
        // SAFETY: as above.
        more = unsafe { Process32NextW(snap.0, &mut entry) } != 0;
    }
    Ok(entries)
}

/// The path a process was launched from. Windows records it at launch and
/// does not follow a later rename or replacement, so it names where the
/// process came from, not which file it runs ([`image_headers`] says that).
pub fn launch_path(pid: u32) -> Result<PathBuf> {
    let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let mut buffer = vec![0u16; 32_768];
    let mut size = buffer.len() as u32;
    // SAFETY: the buffer holds `size` UTF-16 units and outlives the call.
    let ok = unsafe {
        QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut size)
    };
    if ok == 0 {
        return Err(refuse!(
            "process {pid}'s image path is unreadable: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(PathBuf::from(OsString::from_wide(&buffer[..size as usize])))
}

/// Whether two paths name one place, as Windows compares them.
pub fn same_path(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

/// Every running process launched from `path`.
pub fn launched_from(path: &Path) -> Result<Vec<u32>> {
    Ok(snapshot()?
        .into_iter()
        .filter(|entry| launch_path(entry.pid).is_ok_and(|launched| same_path(&launched, path)))
        .map(|entry| entry.pid)
        .collect())
}

/// The first `len` bytes of a process's main image as mapped in memory:
/// its PE headers, which name the build it runs.
pub fn image_headers(pid: u32, len: usize) -> Result<Vec<u8>> {
    let process = open(pid, PROCESS_QUERY_INFORMATION | PROCESS_VM_READ)?;
    let mut module: HMODULE = std::ptr::null_mut();
    let mut needed = 0u32;
    // SAFETY: room for one module handle, the main image's, which comes first.
    let ok = unsafe {
        K32EnumProcessModules(
            process.0,
            &mut module,
            std::mem::size_of::<HMODULE>() as u32,
            &mut needed,
        )
    };
    if ok == 0 || module.is_null() {
        return Err(refuse!(
            "process {pid}'s image is unreadable: {}",
            std::io::Error::last_os_error()
        ));
    }
    let mut bytes = vec![0u8; len];
    let mut read = 0usize;
    // SAFETY: the buffer holds `len` bytes; a module handle is its base address.
    let ok = unsafe {
        ReadProcessMemory(
            process.0,
            module as *const _,
            bytes.as_mut_ptr().cast(),
            len,
            &mut read,
        )
    };
    if ok == 0 || read != len {
        return Err(refuse!(
            "process {pid}'s image headers are unreadable: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(bytes)
}

/// Whether `pid` is still running (false once it has exited or is gone).
pub fn alive(pid: u32) -> bool {
    open(pid, PROCESS_SYNCHRONIZE).is_ok_and(|process| {
        // SAFETY: a zero wait only polls the handle.
        unsafe { WaitForSingleObject(process.0, 0) == WAIT_TIMEOUT }
    })
}

/// Wait for `pid` to exit, up to `limit`; whether it did.
pub fn wait_exit(pid: u32, limit: Duration) -> bool {
    let Ok(process) = open(pid, PROCESS_SYNCHRONIZE) else {
        return true;
    };
    let millis = u32::try_from(limit.as_millis()).unwrap_or(u32::MAX);
    // SAFETY: waits on a handle this call owns.
    unsafe { WaitForSingleObject(process.0, millis) == WAIT_OBJECT_0 }
}

/// End `pid` at once.
pub fn terminate(pid: u32) -> Result<()> {
    let process = open(pid, PROCESS_TERMINATE)?;
    // SAFETY: ends a process this call holds a handle to.
    if unsafe { TerminateProcess(process.0, 1) } == 0 {
        return Err(refuse!(
            "process {pid} could not be ended: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

/// The machine's program data folder (`C:\ProgramData`), from the shell's
/// known folders rather than the environment, which the receiver clears.
pub fn program_data() -> Result<PathBuf> {
    let mut path: windows_sys::core::PWSTR = std::ptr::null_mut();
    // SAFETY: on success the shell allocates the string, freed below.
    let status = unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramData, 0, std::ptr::null_mut(), &mut path) };
    let found = (status == 0 && !path.is_null()).then(|| {
        // SAFETY: a successful call returns a NUL-terminated string.
        let len = (0..).take_while(|&i| unsafe { *path.add(i) } != 0).count();
        // SAFETY: `len` units precede the terminator.
        PathBuf::from(OsString::from_wide(unsafe { std::slice::from_raw_parts(path, len) }))
    });
    // SAFETY: frees the shell's allocation, or nothing when null.
    unsafe { CoTaskMemFree(path.cast()) };
    found.ok_or(refuse!("the program data folder is unknown (status {status:#x})"))
}

/// Whether this process runs elevated, as an administrator.
pub fn elevated() -> Result<bool> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: the pseudo handle needs no closing; the token is closed below.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let token = Owned(token);
    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut size = 0u32;
    // SAFETY: the buffer is a TOKEN_ELEVATION, as the class requires.
    let ok = unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            (&raw mut elevation).cast(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        )
    };
    if ok == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(elevation.TokenIsElevated != 0)
}
