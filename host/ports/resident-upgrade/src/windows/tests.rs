// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! The Windows steps on this host's own executables: staging, the shared
//! file steps, the image identity check against a running process, and the
//! stop. The whole transaction against a stand-in resident under a real
//! `wscript.exe` launcher is `tests/windows_arm.rs`.

use std::cell::Cell;
use std::process::Child;
use std::time::Instant;

use super::*;

fn system_exe(name: &str) -> PathBuf {
    system_directory().join(name)
}

/// A long-running process launched from `path`, a copy of `ping.exe`.
fn ping_from(path: &Path) -> Child {
    fs::copy(system_exe("PING.EXE"), path).unwrap();
    Command::new(path)
        .args(["-n", "60", "127.0.0.1"])
        .stdout(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .unwrap()
}

fn installed() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join("djinn.exe");
    fs::copy(system_exe("PING.EXE"), &binary).unwrap();
    (dir, binary)
}

fn config(binary: &Path) -> Config {
    Config {
        task: "djinn-resident".into(),
        binary: binary.to_path_buf(),
        app_endpoint: r"\\.\pipe\djinn-resident-upgrade-test".into(),
        baseline_sha256: "0".repeat(64),
        baseline_version: "0.0.2".into(),
    }
}

#[test]
fn only_an_executable_for_the_installed_machine_is_staged() {
    let (_dir, binary) = installed();
    let whoami = fs::read(system_exe("whoami.exe")).unwrap();
    stage(&binary, &mut whoami.as_slice()).unwrap();
    assert_eq!(fs::read(files::candidate(&binary)).unwrap(), whoami);
    let mut other = whoami.clone();
    let offset = u32::from_le_bytes(other[0x3c..0x40].try_into().unwrap()) as usize;
    other[offset + 4] ^= 0xff;
    let mut library = fs::read(system_exe("kernel32.dll")).unwrap();
    library.truncate(64 * 1024);
    for package in [other, library, b"\x7fELF\x02\x01\x01".to_vec(), b"MZ".to_vec()] {
        files::discard(&binary).unwrap();
        assert!(stage(&binary, &mut package.as_slice()).is_err());
        assert!(!files::candidate(&binary).exists());
    }
}

#[test]
fn keep_swap_and_restore_move_whole_files() {
    let (_dir, binary) = installed();
    let original = fs::read(&binary).unwrap();
    let package = fs::read(system_exe("whoami.exe")).unwrap();
    stage(&binary, &mut package.as_slice()).unwrap();
    files::keep(&binary).unwrap();
    files::swap(&binary).unwrap();
    assert_eq!(fs::read(&binary).unwrap(), package);
    assert!(!files::candidate(&binary).exists());
    files::restore(&binary).unwrap();
    assert_eq!(fs::read(&binary).unwrap(), original);
    assert_eq!(fs::read(files::rollback(&binary)).unwrap(), original);
    assert!(!files::previous(&binary).exists());
    files::promote(&binary).unwrap();
    assert_eq!(fs::read(files::previous(&binary)).unwrap(), original);
    assert!(!files::rollback(&binary).exists());
    // The second keep leaves the previous binary alone until it is promoted.
    fs::remove_file(&binary).unwrap();
    fs::write(&binary, &package).unwrap();
    files::keep(&binary).unwrap();
    assert_eq!(fs::read(files::previous(&binary)).unwrap(), original);
    files::forget(&binary).unwrap();
    assert!(!files::rollback(&binary).exists());
    assert_eq!(fs::read(files::previous(&binary)).unwrap(), original);
    files::keep(&binary).unwrap();
    files::promote(&binary).unwrap();
    assert_eq!(fs::read(files::previous(&binary)).unwrap(), package);
}

#[test]
fn the_platform_refuses_a_linked_binary_or_folder() {
    let (dir, binary) = installed();
    let system = system_directory();
    assert!(Windows::with_service(NoLauncher::default(), &config(&binary), system.clone()).is_ok());
    let link = dir.path().join("linked.exe");
    if std::os::windows::fs::symlink_file(&binary, &link).is_ok() {
        assert!(Windows::with_service(NoLauncher::default(), &config(&link), system.clone()).is_err());
    }
    let junction = dir.path().join("junction");
    let made = Command::new(system.join("cmd.exe"))
        .args(["/c", "mklink", "/J"])
        .arg(&junction)
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    let through = junction.join("djinn.exe");
    assert!(Windows::with_service(NoLauncher::default(), &config(&through), system.clone()).is_err());
    assert!(Windows::with_service(NoLauncher::default(), &config(Path::new("djinn.exe")), system).is_err());
}

/// The instrument and its control: a running process's mapped headers are
/// its file's; after its hard link is replaced by another build they are
/// not, though its launch path still names the replaced link; restored,
/// they are again.
#[test]
fn a_running_image_is_known_by_its_headers_not_its_path() {
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join("a.exe");
    let mut child = ping_from(&binary);
    std::thread::sleep(Duration::from_millis(300));
    let pid = child.id();
    let mapped = process::image_headers(pid, HEADER).unwrap();
    assert!(image::same_image(&image::head(&binary).unwrap(), &mapped));
    assert!(process::same_path(&process::launch_path(pid).unwrap(), &binary));
    assert_eq!(process::launched_from(&binary).unwrap(), vec![pid]);

    let kept = dir.path().join("kept.exe");
    fs::hard_link(&binary, &kept).unwrap();
    let other = dir.path().join("other.exe");
    fs::copy(system_exe("whoami.exe"), &other).unwrap();
    fs::rename(&other, &binary).unwrap();
    assert!(process::same_path(&process::launch_path(pid).unwrap(), &binary));
    assert!(!image::same_image(&image::head(&binary).unwrap(), &mapped));

    fs::rename(&kept, &binary).unwrap();
    assert!(image::same_image(&image::head(&binary).unwrap(), &mapped));
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(!process::alive(pid));
}

#[test]
fn the_image_base_alone_may_differ() {
    let file = image::head(&system_exe("PING.EXE")).unwrap();
    let offset = u32::from_le_bytes(file[0x3c..0x40].try_into().unwrap()) as usize;
    let mut relocated = file.clone();
    relocated[offset + 24 + 26] ^= 0x5a;
    assert!(image::same_image(&file, &relocated));
    let mut rebuilt = file.clone();
    rebuilt[offset + 8] ^= 0x01;
    assert!(!image::same_image(&file, &rebuilt));
    assert!(!image::same_image(&file, &file[..512]));
}

/// A launcher that does nothing, or relaunches the binary once while the
/// stop waits out the settle interval (a launcher that was not ended).
#[derive(Default)]
struct NoLauncher {
    relaunch: Option<PathBuf>,
    ended: Cell<u32>,
}

impl Service for NoLauncher {
    fn end(&self) -> Result<()> {
        self.ended.set(self.ended.get() + 1);
        if let Some(binary) = self.relaunch.clone() {
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(400));
                let _ = Command::new(&binary)
                    .args(["-n", "30", "127.0.0.1"])
                    .stdout(Stdio::null())
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn();
            });
        }
        Ok(())
    }
    fn start(&self) -> Result<()> {
        Ok(())
    }
    fn launcher(&self) -> &str {
        "wscript.exe"
    }
}

fn platform(binary: &Path, service: NoLauncher) -> Windows<NoLauncher> {
    let mut windows = Windows::with_service(service, &config(binary), system_directory()).unwrap();
    windows.stop_wait = Duration::from_millis(500);
    windows.settle = Duration::from_millis(1200);
    windows
}

/// A resident that ignores the stop request is ended; one relaunched while
/// the stop settles is reported, not swapped under.
#[test]
fn stop_ends_a_deaf_resident_and_refuses_a_relaunch() {
    let dir = tempfile::tempdir().unwrap();
    let binary = dir.path().join("djinn.exe");
    let mut child = ping_from(&binary);
    let windows = platform(&binary, NoLauncher::default());
    let started = Instant::now();
    windows.stop().unwrap();
    assert!(started.elapsed() < Duration::from_secs(20));
    assert!(child.try_wait().unwrap().is_some());
    assert_eq!(windows.service.ended.get(), 1);

    let relaunching = platform(
        &binary,
        NoLauncher {
            relaunch: Some(binary.clone()),
            ..NoLauncher::default()
        },
    );
    let error = relaunching.stop().unwrap_err();
    assert!(error.0.contains("running again"), "{error}");
    for pid in process::launched_from(&binary).unwrap() {
        process::terminate(pid).unwrap();
        process::wait_exit(pid, Duration::from_secs(5));
    }
}

/// The lock is held, and a second holder is refused while it is.
#[test]
fn one_transaction_holds_the_lock() {
    let dir = tempfile::tempdir().unwrap();
    let held = hold_lock(dir.path()).unwrap();
    let other = fs::OpenOptions::new().write(true).open(dir.path().join("lock")).unwrap();
    assert!(other.try_lock().is_err());
    drop(held);
    other.try_lock().unwrap();
}

/// The adapter runs as the owner; a test run is not elevated either.
#[test]
fn this_process_is_not_elevated() {
    assert!(!process::elevated().unwrap());
}

/// The probe against this account's installed resident, read-only: run by
/// name on a host where the owner runs it (`--ignored`).
#[test]
#[ignore = "reads the installed resident of the account running it"]
fn the_installed_resident_probes_healthy() {
    let local = std::env::var_os("LOCALAPPDATA").unwrap();
    let binary = Path::new(&local).join(r"Djinn\bin\djinn.exe");
    let mut config = config(&binary);
    config.app_endpoint = r"\\.\pipe\graphshell-device-app".into();
    let platform = Windows::new(&config).unwrap();
    let probe = platform.probe().unwrap();
    println!("probe: pid {} version {:?} locked {}", probe.pid, probe.version, probe.locked);
    println!("installed sha256 {}", platform.installed_digest().unwrap());
}
