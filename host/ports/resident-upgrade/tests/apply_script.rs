// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! `apply-djinn-dev-release-windows.ps1` against a receiver that refuses
//! before it has read the release: the script reports the receiver's own
//! message and exit code. A native PowerShell pipe reports a closed pipe
//! instead. This executable, copied under their names, stands in for
//! Luggage's publisher and receiver.

use std::process::ExitCode;

#[cfg(not(windows))]
fn main() -> ExitCode {
    ExitCode::SUCCESS
}

#[cfg(windows)]
const REFUSAL: &str = "product is not on this host's allowlist";

#[cfg(windows)]
fn main() -> ExitCode {
    use std::io::{Read, Write};

    let exe = std::env::current_exe().unwrap();
    match exe.file_name().and_then(|name| name.to_str()) {
        Some("luggage-ssh-publish.exe") => {
            let frame = vec![7u8; 8 * 1024 * 1024];
            match std::io::stdout().write_all(&frame) {
                Ok(()) => ExitCode::SUCCESS,
                Err(_) => ExitCode::FAILURE,
            }
        },
        Some("luggage-ssh-update.exe") => {
            let _ = std::io::stdin().read(&mut [0; 16]);
            eprintln!("luggage-ssh-update: {REFUSAL}");
            ExitCode::FAILURE
        },
        _ => {
            refusal_is_reported(&exe);
            println!("test the script reports the receiver's refusal ... ok");
            ExitCode::SUCCESS
        },
    }
}

#[cfg(windows)]
fn refusal_is_reported(exe: &std::path::Path) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("luggage");
    let release = dir.path().join("release");
    std::fs::create_dir_all(root.join("products.d")).unwrap();
    std::fs::create_dir(&release).unwrap();
    for name in ["luggage-ssh-publish.exe", "luggage-ssh-update.exe"] {
        std::fs::copy(exe, root.join(name)).unwrap();
    }
    for name in ["luggage.json", "luggage.json.sig", "djinn.exe"] {
        std::fs::write(release.join(name), "unread").unwrap();
    }
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../mere-resident/release/apply-djinn-dev-release-windows.ps1");
    let output = std::process::Command::new("pwsh")
        .args(["-NoProfile", "-NonInteractive", "-File"])
        .arg(script)
        .arg("-ReleaseDirectory")
        .arg(&release)
        .arg("-Root")
        .arg(&root)
        .output()
        .expect("pwsh 7.4 runs the release scripts");
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{said}");
    // PowerShell wraps its error text, so compare the words alone.
    let words = said.split_whitespace().collect::<String>();
    assert!(words.contains("Publicationexitedwith1"), "{said}");
    assert!(words.contains(&REFUSAL.replace(' ', "")), "{said}");
}
