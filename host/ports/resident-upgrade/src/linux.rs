// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! Linux: the resident is the owner's systemd user unit (`djinn.service`,
//! `install-linux.sh`), its binary in the owner's home. The adapter runs as
//! root under Luggage's receiver, but every step that touches the owner's
//! files or session runs as the owner, in a child with the owner's uid, gid
//! and no other groups: files keep the owner's ownership and labels, and
//! nothing the owner controls is written with root's rights. Root keeps only
//! the journal, in a directory only it writes.

use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{Baseline, Platform, Probe, Result, refuse};

pub mod owner;

/// The adapter's configuration, written by the enrollment.
pub const CONFIG: &str = "/etc/djinn-resident/upgrade.json";
/// The journal's directory, root's alone.
pub const STATE: &str = "/var/lib/djinn-resident-upgrade";
const PATH: &str = "/usr/sbin:/usr/bin:/sbin:/bin";

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// The account whose user unit runs the resident.
    pub owner: String,
    /// The user unit, normally `djinn.service`.
    pub unit: String,
    /// The installed binary, normally `~/.local/share/djinn/bin/djinn`.
    pub binary: PathBuf,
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

/// Read a file only root can have written: root-owned, not writable by
/// group or others, not a link.
pub fn read_trusted(path: &Path) -> Result<Vec<u8>> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.uid() != 0 || meta.mode() & 0o022 != 0 {
        return Err(refuse!(
            "{} must be a root-owned file no one else can write",
            path.display()
        ));
    }
    Ok(fs::read(path)?)
}

/// Require a directory only root writes.
pub fn trusted_dir(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_dir() || meta.uid() != 0 || meta.mode() & 0o022 != 0 {
        return Err(refuse!(
            "{} must be a root-owned directory no one else can write",
            path.display()
        ));
    }
    Ok(())
}

/// The owner's account, from the system's account database.
#[derive(Clone, Debug)]
pub struct Owner {
    pub name: String,
    pub uid: u32,
    pub gid: u32,
    pub home: PathBuf,
}

impl Owner {
    pub fn lookup(name: &str) -> Result<Self> {
        let valid = !name.is_empty()
            && name.len() <= 32
            && name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
            && !name.starts_with('-');
        if !valid {
            return Err(refuse!("{name:?} is not an account name"));
        }
        let output = Command::new("/usr/bin/getent")
            .args(["passwd", name])
            .env_clear()
            .env("PATH", PATH)
            .output()?;
        let line = String::from_utf8_lossy(&output.stdout);
        let fields: Vec<_> = line.trim_end().split(':').collect();
        match fields.as_slice() {
            [found, _, uid, gid, _, home, _] if *found == name => Ok(Self {
                name: name.to_owned(),
                uid: uid
                    .parse()
                    .map_err(|_| refuse!("account {name} has no numeric uid"))?,
                gid: gid
                    .parse()
                    .map_err(|_| refuse!("account {name} has no numeric gid"))?,
                home: PathBuf::from(home),
            }),
            _ => Err(refuse!("account {name} was not found")),
        }
    }

    fn runtime(&self) -> PathBuf {
        PathBuf::from(format!("/run/user/{}", self.uid))
    }
}

/// The Linux platform for one configured resident.
pub struct Linux {
    pub owner: Owner,
    pub unit: String,
    pub binary: PathBuf,
    /// This adapter's own executable, run as the owner for the file steps.
    pub adapter: PathBuf,
}

impl Linux {
    pub fn new(config: &Config, adapter: PathBuf) -> Result<Self> {
        let owner = Owner::lookup(&config.owner)?;
        let unit_ok = config.unit.ends_with(".service")
            && config
                .unit
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"@._-".contains(&b));
        if !unit_ok {
            return Err(refuse!("{:?} is not a service unit name", config.unit));
        }
        if !config.binary.is_absolute() || !config.binary.starts_with(&owner.home) {
            return Err(refuse!(
                "the binary must be an absolute path in the owner's home"
            ));
        }
        let platform = Self {
            owner,
            unit: config.unit.clone(),
            binary: config.binary.clone(),
            adapter,
        };
        let dir = platform
            .binary
            .parent()
            .ok_or(refuse!("the binary has no directory"))?;
        platform.owned_file(dir, true)?;
        platform.owned_file(&platform.binary, false)?;
        Ok(platform)
    }

    /// A path the owner holds: theirs, not a link, not writable by others.
    fn owned_file(&self, path: &Path, dir: bool) -> Result<fs::Metadata> {
        let meta = fs::symlink_metadata(path)?;
        let kind = if dir { meta.is_dir() } else { meta.is_file() };
        if !kind || meta.uid() != self.owner.uid || meta.mode() & 0o022 != 0 {
            return Err(refuse!(
                "{} must be the owner's, not a link, and not writable by others",
                path.display()
            ));
        }
        Ok(meta)
    }

    fn digest(&self, path: &Path) -> Result<String> {
        self.owned_file(path, false)?;
        let mut file = fs::File::open(path)?;
        let mut hasher = Sha256::new();
        let mut block = vec![0; 1 << 20];
        loop {
            match file.read(&mut block)? {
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

    /// A command run as the owner, in a clean environment that reaches the
    /// owner's user manager and session bus; the uid changes only from root.
    fn as_owner(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        // SAFETY: geteuid has no preconditions.
        #[allow(unsafe_code)]
        let root = unsafe { libc::geteuid() } == 0;
        owner_command(&self.owner, program, root)
    }

    fn owner_step(&self, step: &str) -> Command {
        let mut command = self.as_owner(&self.adapter);
        command.args(["owner", step]).arg(&self.binary);
        command
    }

    fn main_pid(&self) -> Result<u32> {
        let mut show = self.as_owner("systemctl");
        show.args(["--user", "show", &self.unit, "-p", "MainPID", "--value"]);
        let output = checked(run(show, None, Duration::from_secs(15))?, "systemctl show")?;
        let pid: u32 = String::from_utf8_lossy(&output.stdout)
            .trim()
            .parse()
            .map_err(|_| refuse!("the unit's main pid is unreadable"))?;
        if pid <= 1 {
            return Err(refuse!("{} is not running", self.unit));
        }
        let exe = fs::metadata(format!("/proc/{pid}/exe"))?;
        let installed = fs::metadata(&self.binary)?;
        if (exe.dev(), exe.ino()) != (installed.dev(), installed.ino()) {
            return Err(refuse!("{} is not running the installed binary", self.unit));
        }
        Ok(pid)
    }

    fn agent_answers(&self, endpoint: &str) -> Result<()> {
        let mut list = self.as_owner("ssh-add");
        list.arg("-l").env("SSH_AUTH_SOCK", endpoint);
        let output = run(list, None, Duration::from_secs(10))?;
        if agent_answered(output.status.code()) {
            Ok(())
        } else {
            Err(refuse!("the owner's agent at {endpoint} did not answer"))
        }
    }
}

/// The status fields the health check reads.
#[derive(Deserialize)]
struct Status {
    pid: u32,
    ready: bool,
    #[serde(default)]
    lock: Option<String>,
    #[serde(default)]
    build: Option<Build>,
    endpoints: Endpoints,
}

#[derive(Deserialize)]
struct Build {
    version: String,
}

#[derive(Deserialize)]
struct Endpoints {
    agent: String,
}

impl Platform for Linux {
    fn installed_digest(&self) -> Result<String> {
        self.digest(&self.binary)
    }

    fn previous_digest(&self) -> Result<Option<String>> {
        let path = owner::previous(&self.binary);
        match fs::symlink_metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
            Ok(_) => self.digest(&path).map(Some),
        }
    }

    fn probe(&self) -> Result<Probe> {
        let pid = self.main_pid()?;
        let mut status = self.as_owner(&self.binary);
        let endpoint = self.owner.runtime().join("graphshell-app.sock");
        status
            .arg("--resident-status")
            .arg("--app-endpoint")
            .arg(endpoint);
        let output = checked(
            run(status, None, Duration::from_secs(20))?,
            "--resident-status",
        )?;
        let status: Status = serde_json::from_slice(&output.stdout)?;
        if !status.ready || status.pid != pid {
            return Err(refuse!(
                "the resident (pid {}) is not ready as the unit's pid {pid}",
                status.pid
            ));
        }
        self.agent_answers(&status.endpoints.agent)?;
        if self.main_pid()? != pid {
            return Err(refuse!("{} restarted during the probe", self.unit));
        }
        Ok(Probe {
            pid,
            version: status.build.map(|build| build.version),
            locked: status.lock.as_deref() == Some("locked"),
        })
    }

    fn stage(&self, candidate: &mut dyn Read) -> Result<String> {
        checked(
            run(
                self.owner_step("stage"),
                Some(candidate),
                Duration::from_secs(120),
            )?,
            "stage",
        )?;
        self.digest(&owner::candidate(&self.binary))
    }

    fn candidate_version(&self) -> Result<String> {
        let mut version = self.as_owner(owner::candidate(&self.binary));
        version.arg("--version");
        let output = checked(
            run(version, None, Duration::from_secs(20))?,
            "the package's --version",
        )?;
        Ok(serde_json::from_slice::<Build>(&output.stdout)?.version)
    }

    fn keep_previous(&self) -> Result<()> {
        checked(
            run(self.owner_step("keep"), None, Duration::from_secs(30))?,
            "keep",
        )
        .map(drop)
    }

    fn swap(&self) -> Result<()> {
        checked(
            run(self.owner_step("swap"), None, Duration::from_secs(30))?,
            "swap",
        )
        .map(drop)
    }

    fn restore(&self) -> Result<()> {
        checked(
            run(self.owner_step("restore"), None, Duration::from_secs(30))?,
            "restore",
        )
        .map(drop)
    }

    fn discard_candidate(&self) {
        let _ = run(self.owner_step("discard"), None, Duration::from_secs(30));
    }

    fn restart(&self) -> Result<()> {
        let mut restart = self.as_owner("systemctl");
        restart.args(["--user", "restart", &self.unit]);
        checked(
            run(restart, None, Duration::from_secs(90))?,
            "systemctl restart",
        )
        .map(drop)
    }

    fn pause(&self, interval: Duration) {
        std::thread::sleep(interval);
    }
}

/// `program` as `owner` (with `drop`, under the owner's uid and gid), in a
/// clean environment that reaches the owner's user manager and session bus.
/// std sets the gid, clears supplementary groups and then sets the uid, in
/// that order; a `pre_exec` hook runs after the uid change, where clearing
/// groups again is refused (EPERM), so none is added.
pub fn owner_command(owner: &Owner, program: impl AsRef<std::ffi::OsStr>, drop: bool) -> Command {
    let runtime = owner.runtime();
    let mut command = Command::new(program);
    command
        .env_clear()
        .env("PATH", PATH)
        .env("HOME", &owner.home)
        .env("USER", &owner.name)
        .env("LOGNAME", &owner.name)
        .env("LC_ALL", "C")
        .env("XDG_RUNTIME_DIR", &runtime)
        .env(
            "DBUS_SESSION_BUS_ADDRESS",
            format!("unix:path={}/bus", runtime.display()),
        )
        .current_dir(&owner.home)
        .stdin(Stdio::null());
    if drop {
        command.uid(owner.uid).gid(owner.gid);
    }
    command
}

/// Whether `ssh-add -l` reached an agent (D48): 0 lists keys, and 1 is any
/// reply the agent gave, an empty list or a refusal (a locked vault's
/// agent refuses); 2 and anything else mean no agent answered.
pub fn agent_answered(code: Option<i32>) -> bool {
    matches!(code, Some(0 | 1))
}

fn checked(output: Output, what: &str) -> Result<Output> {
    if output.status.success() {
        Ok(output)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(refuse!(
            "{what} failed ({}): {}",
            output.status,
            stderr.trim()
        ))
    }
}

/// Run `command` to completion within `limit`, feeding it `input`, killing
/// it past the limit.
pub fn run(mut command: Command, input: Option<&mut dyn Read>, limit: Duration) -> Result<Output> {
    if input.is_some() {
        command.stdin(Stdio::piped());
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (Some(mut stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(refuse!("the child's output was not piped"));
    };
    let out = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).map(|_| bytes)
    });
    let err = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr.read_to_end(&mut bytes).map(|_| bytes)
    });
    if let Some(input) = input {
        let Some(mut stdin) = child.stdin.take() else {
            return Err(refuse!("the child's input was not piped"));
        };
        let copied = io::copy(&mut input.take(owner::MAX_BINARY + 1), &mut stdin);
        drop(stdin);
        if let Err(error) = copied {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error.into());
        }
    }
    let deadline = Instant::now() + limit;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(refuse!(
                "{:?} did not finish within {limit:?}",
                command.get_program()
            ));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let joined = |handle: std::thread::JoinHandle<io::Result<Vec<u8>>>| {
        handle.join().unwrap_or_else(|_| Ok(Vec::new()))
    };
    Ok(Output {
        status,
        stdout: joined(out)?,
        stderr: joined(err)?,
    })
}

#[cfg(test)]
mod tests;
