// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! Windows (long-runs D34): the resident is the owner's scheduled task
//! (`djinn-resident`), whose launcher (`wscript.exe djinn.vbs`) runs
//! `djinn.exe --installed` in a loop and starts it again 5 s after it exits,
//! the binary in the owner's `%LOCALAPPDATA%\Djinn\bin`. The adapter runs as
//! that owner, never elevated: Luggage's receiver is the owner's own process
//! here, so no step crosses a privilege boundary, and the adapter's config
//! and journal live beside its own executable.
//!
//! A running `djinn.exe` cannot be replaced, so the swap and the restore
//! first stop the resident: the task is ended (which ends the launcher, not
//! the resident it started), the resident is asked to stop over its door and
//! ended if it has not within the wait, and nothing launched from the binary
//! may be running a moment after the launcher's restart interval.

use std::fs;
use std::io::{self, Read, Write};
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::Deserialize;

use crate::child::{checked, run};
use crate::files::{self, MAX_BINARY};
use crate::status::{Build, Status, agent_answered};
use crate::{Baseline, Platform, Probe, Result, refuse, sync_dir};

pub mod image;
pub mod process;

use image::HEADER;

/// The adapter's configuration, beside its executable, written by the
/// enrollment.
pub const CONFIG: &str = "upgrade.json";
/// The journal's directory, beside the adapter's executable.
pub const STATE: &str = "state";
const REPARSE_POINT: u32 = 0x400;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The scheduled task that runs the resident, normally `djinn-resident`.
    pub task: String,
    /// The installed binary, normally `%LOCALAPPDATA%\Djinn\bin\djinn.exe`.
    pub binary: PathBuf,
    /// The resident's app door, normally `\\.\pipe\graphshell-device-app`.
    pub app_endpoint: String,
    pub baseline_sha256: String,
    pub baseline_version: String,
}

impl Config {
    pub fn baseline(&self) -> Baseline {
        Baseline {
            sha256: self.baseline_sha256.clone(),
            version: self.baseline_version.clone(),
        }
    }
}

/// A path that is what it says, not a link or junction elsewhere.
fn plain(path: &Path, dir: bool) -> Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path)?;
    let kind = if dir { meta.is_dir() } else { meta.is_file() };
    if !kind || meta.file_attributes() & REPARSE_POINT != 0 {
        return Err(refuse!(
            "{} must be a {}, not a link",
            path.display(),
            if dir { "directory" } else { "file" }
        ));
    }
    Ok(meta)
}

pub fn plain_dir(path: &Path) -> Result<()> {
    plain(path, true).map(drop)
}

/// Read a file that is not a link.
pub fn read_plain(path: &Path) -> Result<Vec<u8>> {
    plain(path, false)?;
    Ok(fs::read(path)?)
}

/// Hold the adapter's lock in `state` until the returned file is dropped,
/// so one transaction runs at a time. Windows locks only a file opened for
/// reading or writing; one opened to append alone is refused.
pub fn hold_lock(state: &Path) -> Result<fs::File> {
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(state.join("lock"))?;
    lock.lock()?;
    Ok(lock)
}

/// The Windows directory's `System32`, from `SystemRoot` when it is
/// absolute.
pub fn system_directory() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .filter(|root| root.is_absolute())
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
        .join("System32")
}

/// `program` in a cleared environment that still names the Windows
/// directory, with no console window of its own.
pub fn command(system: &Path, program: impl AsRef<std::ffi::OsStr>) -> Command {
    let root = system.parent().unwrap_or(system);
    let mut command = Command::new(program);
    command
        .env_clear()
        .env("SystemRoot", root)
        .env("windir", root)
        .env("PATH", system)
        .current_dir(system)
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    command
}

/// What starts and ends the resident's launcher.
pub trait Service {
    /// End the launcher. The resident it started keeps running.
    fn end(&self) -> Result<()>;
    /// Start the launcher, which starts the resident.
    fn start(&self) -> Result<()>;
    /// The launcher's image name: the resident's parent process.
    fn launcher(&self) -> &str;
}

/// The owner's scheduled task, through `schtasks.exe`.
pub struct Task {
    pub name: String,
    pub system: PathBuf,
}

impl Service for Task {
    fn end(&self) -> Result<()> {
        // A task that is not running refuses `/End`; the stop that follows
        // checks what is running instead.
        let mut end = command(&self.system, self.system.join("schtasks.exe"));
        end.args(["/End", "/TN", &self.name]);
        run(end, None, Duration::from_secs(30)).map(drop)
    }

    fn start(&self) -> Result<()> {
        let mut start = command(&self.system, self.system.join("schtasks.exe"));
        start.args(["/Run", "/TN", &self.name]);
        checked(run(start, None, Duration::from_secs(30))?, "schtasks /Run").map(drop)
    }

    fn launcher(&self) -> &str {
        "wscript.exe"
    }
}

/// The Windows platform for one configured resident.
pub struct Windows<S = Task> {
    pub service: S,
    pub binary: PathBuf,
    pub app_endpoint: String,
    pub ssh_add: PathBuf,
    /// Where Windows' OpenSSH reads its machine configuration; `ssh-add`
    /// fails without it named.
    pub program_data: PathBuf,
    pub system: PathBuf,
    /// How long the resident gets to stop when asked.
    pub stop_wait: Duration,
    /// How long nothing may be relaunched after the launcher ends: longer
    /// than the launcher's 5 s restart interval.
    pub settle: Duration,
}

impl Windows<Task> {
    pub fn new(config: &Config) -> Result<Self> {
        let task_ok = !config.task.is_empty()
            && config
                .task
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
        if !task_ok {
            return Err(refuse!("{:?} is not a task name", config.task));
        }
        if !config.app_endpoint.starts_with(r"\\.\pipe\") {
            return Err(refuse!("{:?} is not a pipe", config.app_endpoint));
        }
        let system = system_directory();
        Self::with_service(
            Task {
                name: config.task.clone(),
                system: system.clone(),
            },
            config,
            system,
        )
    }
}

impl<S: Service> Windows<S> {
    pub fn with_service(service: S, config: &Config, system: PathBuf) -> Result<Self> {
        let binary = &config.binary;
        let exe = binary
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"));
        if !binary.is_absolute() || !exe {
            return Err(refuse!("the binary must be an absolute path to an .exe"));
        }
        plain(binary.parent().ok_or(refuse!("the binary has no directory"))?, true)?;
        plain(binary, false)?;
        Ok(Self {
            service,
            binary: binary.clone(),
            app_endpoint: config.app_endpoint.clone(),
            ssh_add: system.join(r"OpenSSH\ssh-add.exe"),
            program_data: process::program_data()?,
            system,
            stop_wait: Duration::from_secs(30),
            settle: Duration::from_secs(7),
        })
    }

    fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        command(&self.system, program)
    }

    fn digest(&self, path: &Path) -> Result<String> {
        plain(path, false)?;
        files::sha256(&mut fs::File::open(path)?)
    }

    fn kept_digest(&self, path: &Path) -> Result<Option<String>> {
        match fs::symlink_metadata(path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
            Ok(_) => self.digest(path).map(Some),
        }
    }

    /// The resident at `pid` is the task's: launched from the binary by the
    /// launcher, and running the installed file's build.
    fn running_installed(&self, pid: u32) -> Result<()> {
        let launched = process::launch_path(pid)?;
        if !process::same_path(&launched, &self.binary) {
            return Err(refuse!(
                "the resident (pid {pid}) was launched from {}, not the installed binary",
                launched.display()
            ));
        }
        let processes = process::snapshot()?;
        let parent = processes
            .iter()
            .find(|entry| entry.pid == pid)
            .and_then(|entry| processes.iter().find(|parent| parent.pid == entry.parent));
        if !parent.is_some_and(|parent| parent.name.eq_ignore_ascii_case(self.service.launcher())) {
            return Err(refuse!(
                "the resident (pid {pid}) was not started by its launcher {}",
                self.service.launcher()
            ));
        }
        let file = image::head(&self.binary)?;
        let mapped = process::image_headers(pid, file.len())?;
        if !image::same_image(&file, &mapped) {
            return Err(refuse!(
                "the resident (pid {pid}) is not running the installed binary"
            ));
        }
        Ok(())
    }

    fn agent_answers(&self, endpoint: &str) -> Result<()> {
        let mut list = self.command(&self.ssh_add);
        list.arg("-l")
            .env("SSH_AUTH_SOCK", endpoint)
            .env("ProgramData", &self.program_data);
        let output = run(list, None, Duration::from_secs(10))?;
        if agent_answered(output.status.code()) {
            Ok(())
        } else {
            Err(refuse!("the owner's agent at {endpoint} did not answer"))
        }
    }

    /// Stop the resident and its launcher; nothing launched from the binary
    /// is running when this returns.
    pub fn stop(&self) -> Result<()> {
        self.service.end()?;
        let running = process::launched_from(&self.binary)?;
        if !running.is_empty() {
            let mut stop = self.command(&self.binary);
            stop.args(["--stop-resident", "--app-endpoint", &self.app_endpoint]);
            let _ = run(stop, None, Duration::from_secs(20));
            for &pid in &running {
                if process::wait_exit(pid, self.stop_wait) {
                    continue;
                }
                process::terminate(pid)?;
                if !process::wait_exit(pid, Duration::from_secs(10)) {
                    return Err(refuse!("the resident (pid {pid}) could not be ended"));
                }
                eprintln!(
                    "djinn-resident-upgrade: the resident (pid {pid}) did not stop when asked, so it was ended"
                );
            }
        }
        std::thread::sleep(self.settle);
        let left = process::launched_from(&self.binary)?;
        if !left.is_empty() {
            return Err(refuse!(
                "the resident is running again ({left:?}) after its launcher was ended"
            ));
        }
        Ok(())
    }
}

/// Write the candidate from `input`, refusing anything but a Windows
/// executable for the installed machine, or more than [`MAX_BINARY`] bytes.
pub fn stage(binary: &Path, input: &mut dyn Read) -> Result<()> {
    let dir = files::workdir(binary);
    match fs::create_dir(&dir) {
        Ok(()) => {},
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {},
        Err(error) => return Err(error.into()),
    }
    plain(&dir, true)?;
    let installed = image::head(binary)?;
    let mut header = vec![0; HEADER];
    input
        .read_exact(&mut header)
        .map_err(|_| refuse!("the package is shorter than a Windows executable's headers"))?;
    if !image::same_machine(&installed, &header) {
        return Err(refuse!(
            "the package is not a Windows executable for the installed machine"
        ));
    }
    let temp = dir.join("candidate.tmp");
    let _ = fs::remove_file(&temp);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    file.write_all(&header)?;
    let copied = io::copy(&mut input.take(MAX_BINARY), &mut file)?;
    if copied + HEADER as u64 > MAX_BINARY || input.read(&mut [0])? != 0 {
        drop(file);
        let _ = fs::remove_file(&temp);
        return Err(refuse!("the package exceeds {MAX_BINARY} bytes"));
    }
    file.sync_all()?;
    drop(file);
    fs::rename(&temp, files::candidate(binary))?;
    sync_dir(&dir)
}

impl<S: Service> Platform for Windows<S> {
    fn installed_digest(&self) -> Result<String> {
        self.digest(&self.binary)
    }

    fn previous_digest(&self) -> Result<Option<String>> {
        self.kept_digest(&files::previous(&self.binary))
    }

    fn rollback_digest(&self) -> Result<Option<String>> {
        self.kept_digest(&files::rollback(&self.binary))
    }

    fn probe(&self) -> Result<Probe> {
        let mut status = self.command(&self.binary);
        status.args(["--resident-status", "--app-endpoint", &self.app_endpoint]);
        let output = checked(
            run(status, None, Duration::from_secs(20))?,
            "--resident-status",
        )?;
        let status: Status = serde_json::from_slice(&output.stdout)?;
        if !status.ready {
            return Err(refuse!("the resident (pid {}) is not ready", status.pid));
        }
        self.running_installed(status.pid)?;
        self.agent_answers(&status.endpoints.agent)?;
        if !process::alive(status.pid) {
            return Err(refuse!("the resident restarted during the probe"));
        }
        Ok(Probe {
            pid: status.pid,
            version: status.build.map(|build| build.version),
            locked: status.lock.as_deref() == Some("locked"),
            services: status.services,
        })
    }

    fn stage(&self, candidate: &mut dyn Read) -> Result<String> {
        stage(&self.binary, candidate)?;
        self.digest(&files::candidate(&self.binary))
    }

    fn candidate_version(&self) -> Result<String> {
        let mut version = self.command(files::candidate(&self.binary));
        version.arg("--version");
        let output = checked(
            run(version, None, Duration::from_secs(20))?,
            "the package's --version",
        )?;
        Ok(serde_json::from_slice::<Build>(&output.stdout)?.version)
    }

    fn keep_rollback(&self) -> Result<()> {
        files::keep(&self.binary)
    }

    fn swap(&self) -> Result<()> {
        self.stop()?;
        files::swap(&self.binary)
    }

    fn restore(&self) -> Result<()> {
        self.stop()?;
        files::restore(&self.binary)
    }

    fn promote(&self) -> Result<()> {
        files::promote(&self.binary)
    }

    fn forget_rollback(&self) {
        let _ = files::forget(&self.binary);
    }

    fn discard_candidate(&self) {
        let _ = files::discard(&self.binary);
    }

    fn restart(&self) -> Result<()> {
        if !process::launched_from(&self.binary)?.is_empty() {
            self.stop()?;
        }
        self.service.start()
    }

    fn pause(&self, interval: Duration) {
        std::thread::sleep(interval);
    }
}

#[cfg(test)]
mod tests;
