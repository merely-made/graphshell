// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! `djinn-resident-upgrade running-version | install VERSION`, run by
//! Luggage's receiver with the verified binary on stdin for `install`: as
//! root on Linux, where `owner STEP BINARY` is the adapter's own file step
//! run as the owner, and as the owner on Windows.

use std::process::ExitCode;

const USAGE: &str = "usage: djinn-resident-upgrade running-version | install VERSION";

/// Say what the health check did with the services, on standard error:
/// Luggage's receiver discards `install`'s standard output.
#[cfg(any(target_os = "linux", windows))]
fn installed(services: djinn_resident_upgrade::ServicesCheck) -> djinn_resident_upgrade::Result<()> {
    eprintln!("djinn-resident-upgrade: {services}");
    Ok(())
}

#[cfg(target_os = "linux")]
fn run(args: &[String]) -> djinn_resident_upgrade::Result<()> {
    use std::path::{Path, PathBuf};

    use djinn_resident_upgrade::linux::{self, Config, Linux};
    use djinn_resident_upgrade::{Journal, Pace, Upgrade, refuse};

    // SAFETY: geteuid has no preconditions.
    #[allow(unsafe_code)]
    let root = unsafe { libc::geteuid() } == 0;
    if let [step, name, binary] = args
        && step == "owner"
    {
        if root {
            return Err(refuse!("owner steps run as the owner, never as root"));
        }
        return linux::owner::run(name, Path::new(binary));
    }
    if !root {
        return Err(refuse!("the resident upgrade adapter runs as root"));
    }
    // SAFETY: ignoring SIGHUP and setting the umask have no preconditions;
    // a dropped SSH session must leave the transaction to finish or roll back.
    #[allow(unsafe_code)]
    unsafe {
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
        libc::umask(0o077);
    }
    let config: Config = serde_json::from_slice(&linux::read_trusted(Path::new(linux::CONFIG))?)?;
    let state = Path::new(linux::STATE);
    linux::trusted_dir(state)?;
    let lock = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(state.join("lock"))?;
    lock.lock()?;
    let adapter = PathBuf::from("/usr/local/libexec/djinn-resident-upgrade");
    let upgrade = Upgrade {
        platform: Linux::new(&config, adapter)?,
        journal: Journal::new(state),
        baseline: config.baseline(),
        pace: Pace::default(),
    };
    match args {
        [command] if command == "running-version" => {
            println!("{}", upgrade.running_version()?);
            Ok(())
        },
        [command, version] if command == "install" => {
            installed(upgrade.install(version, &mut std::io::stdin().lock())?)
        },
        _ => Err(refuse!("{USAGE}")),
    }
}

/// Windows (D34): run by the owner's own receiver, never elevated; the
/// config and the journal are beside this executable.
#[cfg(windows)]
fn run(args: &[String]) -> djinn_resident_upgrade::Result<()> {
    use djinn_resident_upgrade::windows::{self, Config, Windows};
    use djinn_resident_upgrade::{Journal, Pace, Upgrade, refuse};

    if windows::process::elevated()? {
        return Err(refuse!(
            "the resident upgrade adapter runs as the resident's owner, never elevated"
        ));
    }
    let exe = std::env::current_exe()?;
    let home = exe
        .parent()
        .ok_or(refuse!("the adapter has no directory"))?;
    windows::plain_dir(home)?;
    let config: Config = serde_json::from_slice(&windows::read_plain(&home.join(windows::CONFIG))?)?;
    let state = home.join(windows::STATE);
    windows::plain_dir(&state)?;
    let _lock = windows::hold_lock(&state)?;
    let upgrade = Upgrade {
        platform: Windows::new(&config)?,
        journal: Journal::new(&state),
        baseline: config.baseline(),
        pace: Pace::default(),
    };
    match args {
        [command] if command == "running-version" => {
            println!("{}", upgrade.running_version()?);
            Ok(())
        },
        [command, version] if command == "install" => {
            installed(upgrade.install(version, &mut std::io::stdin().lock())?)
        },
        _ => Err(refuse!("{USAGE}")),
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn run(_: &[String]) -> djinn_resident_upgrade::Result<()> {
    Err(djinn_resident_upgrade::Error(format!(
        "{USAGE}: this platform's arm is not built yet (Linux, then Windows, then macOS, long-runs D35)"
    )))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("djinn-resident-upgrade: {error}");
            ExitCode::FAILURE
        },
    }
}
