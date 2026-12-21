use std::path::Path;
use std::process::{Command, Output};

fn cli(args: &[&str], file: &Path, flags: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_graphshell-wasi"))
        .args(args)
        .arg(file)
        .args(flags)
        .output()
        .unwrap()
}

fn program(extra: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(component
        (core module $m (func (export "run") (result i32) i32.const 0))
        (core instance $i (instantiate $m))
        (func $run (result (result)) (canon lift (core func $i "run")))
        (instance $cmd (export "run" (func $run)))
        (export "wasi:cli/run@0.2.0" (instance $cmd))
        {extra})"#
    ))
    .unwrap()
}

#[test]
fn saved_key_cannot_supply_or_expand_a_directory_grant() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("program.wasm");
    std::fs::write(&file, program("")).unwrap();
    let grant = format!("/input={}", dir.path().display());
    let flags = ["--ro", &grant];
    let output = cli(&["bind"], &file, &flags);
    assert!(output.status.success(), "{output:?}");
    let key = String::from_utf8(output.stdout).unwrap();
    let args = ["launch", key.trim()];
    for changed in [&[][..], &["--rw", &grant][..]] {
        let denied = cli(&args, &file, changed);
        assert!(!denied.status.success());
        assert!(String::from_utf8_lossy(&denied.stderr).contains("inspect again"));
    }
    assert!(cli(&args, &file, &flags).status.success());
}

#[test]
fn malformed_p3_entry_does_not_launch_the_working_p2_export() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("dual.wasm");
    let dual = program(r#"(instance $bad) (export "wasi:cli/run@0.3.0" (instance $bad))"#);
    std::fs::write(&file, dual).unwrap();
    let inspection = cli(&["inspect"], &file, &[]);
    assert!(inspection.status.success());
    let text = String::from_utf8(inspection.stdout).unwrap();
    assert!(
        text.contains("Command03") && text.contains("unavailable"),
        "{text}"
    );
    assert!(!cli(&["run"], &file, &[]).status.success());
}
