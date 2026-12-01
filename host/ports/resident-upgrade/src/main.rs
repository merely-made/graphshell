// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! `djinn-resident-upgrade running-version | install VERSION`, run as root
//! by Luggage's receiver with the verified binary on stdin for `install`.
//! `owner STEP BINARY` is the adapter's own file step, run as the owner.

use std::process::ExitCode;

const USAGE: &str = "usage: djinn-resident-upgrade running-version | install VERSION";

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
            upgrade.install(version, &mut std::io::stdin().lock())
        },
        _ => Err(refuse!("{USAGE}")),
    }
}

#[cfg(not(target_os = "linux"))]
fn run(_: &[String]) -> djinn_resident_upgrade::Result<()> {
    Err(djinn_resident_upgrade::Error(format!(
        "{USAGE}: this platform's arm is not built yet (Linux first, long-runs D35)"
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
