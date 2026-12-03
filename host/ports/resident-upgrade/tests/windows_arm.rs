// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! The Windows arm's whole transaction against a stand-in resident run by a
//! real `wscript.exe` loop, as the `djinn-resident` task runs the real one;
//! Task Scheduler's start and end are replaced (by starting and ending that
//! `wscript.exe`), `ssh-add` is this stand-in too, and the waits are shorter. This test executable is its own stand-in: launched
//! with a resident's arguments it acts as one, reading the version it
//! reports from a marker appended to its own file, and each copy gets a
//! link time of its own in its headers, as separate builds have.

use std::process::ExitCode;

fn main() -> ExitCode {
    #[cfg(windows)]
    {
        let args: Vec<String> = std::env::args().skip(1).collect();
        if let Some(code) = arm::stand_in(&args) {
            return code;
        }
        arm::scenario();
    }
    ExitCode::SUCCESS
}

#[cfg(windows)]
mod arm {
use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use djinn_resident_upgrade::windows::{self, Config, Service, Windows, process};
use djinn_resident_upgrade::{
    Baseline, Journal, Pace, Pending, Platform, Result, ServicesCheck, Upgrade, files,
};

const MARK: &[u8] = b"\nstand-in reports ";

/// The version and flags marked on this copy: `none` for the baseline,
/// `broken` to exit after starting, `offers=a,b` for a services report with
/// those routes open and the reservoir open when it names `reservoir`.
fn marker() -> String {
    let bytes = fs::read(std::env::current_exe().unwrap()).unwrap();
    let at = bytes
        .windows(MARK.len())
        .rposition(|w| w == MARK)
        .expect("a marked copy");
    String::from_utf8_lossy(&bytes[at + MARK.len()..]).trim().to_owned()
}

/// Act as the resident (or its `ssh-add`) for the arguments, when they are
/// a resident's.
pub fn stand_in(args: &[String]) -> Option<ExitCode> {
    let endpoint = |args: &[String]| {
        let at = args.iter().position(|a| a == "--app-endpoint")?;
        args.get(at + 1).map(PathBuf::from)
    };
    match args.first().map(String::as_str) {
        // Windows' own `ssh-add` fails unless ProgramData is named.
        Some("-l") => Some(if std::env::var("SSH_AUTH_SOCK").as_deref() == Ok("answering")
            && std::env::var_os("ProgramData").is_some_and(|dir| Path::new(&dir).is_dir())
        {
            ExitCode::SUCCESS
        } else {
            ExitCode::from(2)
        }),
        Some("--version") => {
            let mark = marker();
            let version = mark.split_whitespace().next().unwrap_or_default();
            println!("{{\"version\":\"{version}\",\"commit\":null,\"dirty\":false}}");
            Some(ExitCode::SUCCESS)
        },
        Some("--resident-status") => {
            let status = fs::read_to_string(endpoint(args)?).ok()?;
            print!("{status}");
            Some(ExitCode::SUCCESS)
        },
        Some("--stop-resident") => {
            let stop = endpoint(args)?.with_extension("stop");
            fs::write(stop, "stop").ok()?;
            Some(ExitCode::SUCCESS)
        },
        Some("--installed") => {
            let path = endpoint(args)?;
            let mark = marker();
            let mut words = mark.split_whitespace();
            let version = words.next().unwrap_or_default();
            if mark.contains("broken") {
                std::thread::sleep(Duration::from_millis(300));
                return Some(ExitCode::FAILURE);
            }
            let build = match version {
                "none" => "null".to_owned(),
                version => format!("{{\"version\":\"{version}\"}}"),
            };
            let services = mark
                .split_whitespace()
                .find_map(|word| word.strip_prefix("offers="))
                .map(|offers| {
                    let names: Vec<&str> = offers.split(',').collect();
                    let state = if names.contains(&"reservoir") { "open" } else { "unavailable" };
                    let routes: Vec<String> = names
                        .iter()
                        .map(|name| format!("{{\"name\":\"{name}\",\"opened\":true}}"))
                        .collect();
                    format!(
                        "\"services\":{{\"reservoir\":\"{state}\",\"meres\":{{\"configured\":0,\"opened\":0}},\
                         \"routes\":[{}],\"applications\":[]}},",
                        routes.join(",")
                    )
                })
                .unwrap_or_default();
            let status = format!(
                "{{\"pid\":{},\"ready\":true,\"lock\":\"unlocked\",\"build\":{build},{services}\
                 \"endpoints\":{{\"agent\":\"answering\"}}}}",
                std::process::id()
            );
            let temp = path.with_extension("tmp");
            fs::write(&temp, status).ok()?;
            fs::rename(&temp, &path).ok()?;
            let stop = path.with_extension("stop");
            for _ in 0..6000 {
                if stop.exists() {
                    let _ = fs::remove_file(&path);
                    let _ = fs::remove_file(&stop);
                    return Some(ExitCode::SUCCESS);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Some(ExitCode::FAILURE)
        },
        _ => None,
    }
}

/// A copy of this executable that reports `mark`, with link time `stamp`.
fn build(mark: &str, stamp: u32) -> Vec<u8> {
    let mut bytes = fs::read(std::env::current_exe().unwrap()).unwrap();
    let offset = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    bytes[offset + 8..offset + 12].copy_from_slice(&stamp.to_le_bytes());
    bytes.extend_from_slice(MARK);
    bytes.extend_from_slice(mark.as_bytes());
    bytes.push(b'\n');
    bytes
}

/// `wscript.exe` running the launcher loop the installer writes, started
/// and ended directly in place of the scheduled task.
struct Loop {
    script: PathBuf,
    pid: Cell<Option<u32>>,
}

impl Service for Loop {
    fn end(&self) -> Result<()> {
        if let Some(pid) = self.pid.take() {
            let _ = process::terminate(pid);
            process::wait_exit(pid, Duration::from_secs(10));
        }
        Ok(())
    }
    fn start(&self) -> Result<()> {
        let system = windows::system_directory();
        let child = windows::command(&system, system.join("wscript.exe"))
            .arg(&self.script)
            .spawn()?;
        self.pid.set(Some(child.id()));
        Ok(())
    }
    fn launcher(&self) -> &str {
        "wscript.exe"
    }
}

fn sha256(bytes: &[u8]) -> String {
    files::sha256(&mut &bytes[..]).unwrap()
}

type Arm = Upgrade<Windows<Loop>>;
type Case = fn(&Arm, &Path);

/// A stand-in baseline installed in a fresh directory, its launcher loop
/// written but not started, and the transaction over it.
fn installed() -> (tempfile::TempDir, Arm, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let bin = root.join("bin");
    fs::create_dir(&bin).unwrap();
    let binary = bin.join("djinn.exe");
    let status = root.join("status.json");
    let baseline = build("none", 1_000);
    fs::write(&binary, &baseline).unwrap();
    let command = format!(
        "\"\"{}\"\" --installed --app-endpoint \"\"{}\"\"",
        binary.display(),
        status.display()
    );
    let script = root.join("djinn.vbs");
    fs::write(
        &script,
        format!(
            "Set shell = CreateObject(\"WScript.Shell\")\r\nDo\r\n  shell.Run \"{command}\", 0, True\r\n  \
             WScript.Sleep 1000\r\nLoop\r\n"
        ),
    )
    .unwrap();
    let config = Config {
        task: "unused".into(),
        binary: binary.clone(),
        app_endpoint: status.display().to_string(),
        baseline_sha256: sha256(&baseline),
        baseline_version: "0.0.2".into(),
    };
    let service = Loop {
        script,
        pid: Cell::new(None),
    };
    let mut platform = Windows::with_service(service, &config, windows::system_directory()).unwrap();
    platform.ssh_add = std::env::current_exe().unwrap();
    platform.stop_wait = Duration::from_secs(5);
    platform.settle = Duration::from_millis(1500);
    let state = root.join("state");
    fs::create_dir(&state).unwrap();
    let upgrade = Upgrade {
        platform,
        journal: Journal::new(&state),
        baseline: Baseline {
            sha256: sha256(&baseline),
            version: "0.0.2".into(),
        },
        pace: Pace {
            attempts: 60,
            interval: Duration::from_millis(250),
        },
    };
    (dir, upgrade, binary)
}

pub fn scenario() {
    let (_dir, upgrade, binary) = installed();
    let cases: [(&str, Case); 6] = [
        ("the baseline runs and reports its version by digest", |u, _| {
            u.platform.service.start().unwrap();
            let mut version = Err(djinn_resident_upgrade::Error(String::new()));
            for _ in 0..40 {
                version = u.running_version();
                if version.is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            assert_eq!(version.unwrap(), "0.0.2");
        }),
        ("N to N+1 is applied and N kept", |u, binary| {
            let next = build("0.0.3-dev.1", 2_000);
            let check = u.install("0.0.3-dev.1", &mut next.as_slice()).unwrap();
            assert_eq!(check, ServicesCheck::NoneBefore);
            assert_eq!(fs::read(binary).unwrap(), next);
            assert_eq!(u.running_version().unwrap(), "0.0.3-dev.1");
            assert_eq!(u.platform.previous_digest().unwrap(), Some(u.baseline.sha256.clone()));
        }),
        ("a broken N+2 is rolled back to N+1", |u, binary| {
            let broken = build("0.0.3-dev.2 broken", 3_000);
            let error = u.install("0.0.3-dev.2", &mut broken.as_slice()).unwrap_err();
            assert!(error.0.contains("previous resident was restored"), "{error}");
            assert_eq!(u.running_version().unwrap(), "0.0.3-dev.1");
            assert_eq!(fs::read(binary).unwrap(), build("0.0.3-dev.1", 2_000));
            // The failed install did not replace the kept baseline.
            assert_eq!(u.platform.previous_digest().unwrap(), Some(u.baseline.sha256.clone()));
            assert_eq!(u.platform.rollback_digest().unwrap(), None);
        }),
        ("a build that reports services is applied over one that does not, and said so", |u, binary| {
            let next = build("0.0.3-dev.4 offers=reservoir,inference.ask", 2_100);
            let check = u.install("0.0.3-dev.4", &mut next.as_slice()).unwrap();
            assert_eq!(check, ServicesCheck::NoneBefore);
            assert_eq!(fs::read(binary).unwrap(), next);
        }),
        ("a healthy build that lost the reservoir is rolled back, and one that has it is applied", |u, binary| {
            let current = fs::read(binary).unwrap();
            let kept = u.platform.previous_digest().unwrap();
            let lost = build("0.0.3-dev.5 offers=inference.ask", 2_200);
            let error = u.install("0.0.3-dev.5", &mut lost.as_slice()).unwrap_err();
            assert!(error.0.contains("the reservoir (unavailable)"), "{error}");
            assert!(error.0.contains("previous resident was restored"), "{error}");
            assert_eq!(fs::read(binary).unwrap(), current);
            assert_eq!(u.running_version().unwrap(), "0.0.3-dev.4");
            assert_eq!(u.platform.previous_digest().unwrap(), kept);
            let next = build("0.0.3-dev.6 offers=inference.ask,reservoir", 2_300);
            let check = u.install("0.0.3-dev.6", &mut next.as_slice()).unwrap();
            assert_eq!(check, ServicesCheck::Compared);
            assert_eq!(u.platform.previous_digest().unwrap(), Some(sha256(&current)));
        }),
        ("a file replaced under the running resident fails the probe, and restored passes", |u, binary| {
            let healthy = u.platform.probe().unwrap();
            let kept = binary.with_file_name("kept.exe");
            fs::hard_link(binary, &kept).unwrap();
            let other = binary.with_file_name("other.exe");
            fs::write(&other, build("0.0.3-dev.6", 4_000)).unwrap();
            fs::rename(&other, binary).unwrap();
            let error = u.platform.probe().unwrap_err();
            assert!(error.0.contains("not running the installed binary"), "{error}");
            fs::rename(&kept, binary).unwrap();
            assert_eq!(u.platform.probe().unwrap().pid, healthy.pid);
        }),
    ];
    let mut failed = 0;
    for (name, case) in cases {
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| case(&upgrade, &binary)));
        println!("test {name} ... {}", if outcome.is_ok() { "ok" } else { "FAILED" });
        if outcome.is_err() {
            failed += 1;
            break;
        }
    }
    if failed == 0 {
        interrupted(&upgrade, &binary);
    }
    upgrade.platform.service.end().unwrap();
    let _ = upgrade.platform.stop();
    assert_eq!(failed, 0, "{failed} Windows arm case failed");
}

/// A swap left journalled, the broken binary in place and running, is
/// rolled back on the next call.
fn interrupted(upgrade: &Arm, binary: &Path) {
    let platform = &upgrade.platform;
    platform.keep_rollback().unwrap();
    upgrade
        .journal
        .write(&Pending {
            previous_sha256: platform.installed_digest().unwrap(),
            previous_version: "0.0.3-dev.6".into(),
            version: "0.0.3-dev.7".into(),
        })
        .unwrap();
    platform.stop().unwrap();
    // A new file renamed into place, as a swap does: the kept previous is
    // a hard link to the old one, which must not be written through.
    let broken = binary.with_file_name("broken.exe");
    fs::write(&broken, build("0.0.3-dev.7 broken", 5_000)).unwrap();
    fs::rename(&broken, binary).unwrap();
    platform.service.start().unwrap();
    assert_eq!(upgrade.running_version().unwrap(), "0.0.3-dev.6");
    assert_eq!(upgrade.journal.read().unwrap(), None);
    println!("test an interrupted swap is rolled back on the next call ... ok");
}
}
