use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::Value;
use tempfile::TempDir;

const GOOD: &str = "component-model/test/good.wast";
const WRONG: &str = "component-model/test/wrong.wast";
const NEW: &str = "component-model/test/new.wast";
const LATER: &str = "component-model/test/later.wast";
const FINE: &str = "wasi-testsuite/tests/rust/testsuite/wasm32-wasip3/fine.wasm";
const FAILS: &str = "wasi-testsuite/tests/rust/testsuite/wasm32-wasip3/fails.wasm";
const EXIT: &str = "wasi-testsuite/tests/rust/testsuite/wasm32-wasip3/fails.json";
const RECORD: &str = "records/component.sha256";
const SUPPORT: &str = "support.toml";

const EXPECTED: &str = r#"
[[claim]]
name = "the script"
suite = "component"
cases = ["good"]

[[claim]]
name = "the programs"
suite = "wasi-0.3"
cases = ["f*"]

[[known]]
suite = "component"
cases = ["wrong"]
outcome = "failed"
at = ["2"]
why = "one is not two"

[[known]]
suite = "component"
cases = ["later"]
outcome = "unsupported"
needs = ["component-model-map"]
why = "maps are gated"

[[requires]]
machine = "luck"
suite = "component"
cases = ["good"]
"#;

struct Bench(TempDir);

fn said(output: &Output) -> String {
    [&output.stdout[..], &output.stderr]
        .map(String::from_utf8_lossy)
        .concat()
}

fn done(command: &mut Command) -> String {
    let output = command.output().unwrap();
    assert!(output.status.success(), "{}", said(&output));
    said(&output)
}

fn driver() -> Command {
    Command::new(env!("CARGO_BIN_EXE_graphshell-wasm-tests"))
}

fn program(exit: i32) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(component
        (core module $m (func (export "run") (result i32) i32.const {exit}))
        (core instance $i (instantiate $m))
        (func $run (result (result)) (canon lift (core func $i "run")))
        (instance $cmd (export "run" (func $run)))
        (export "wasi:cli/run@0.2.0" (instance $cmd)))"#
    ))
    .unwrap()
}

impl Bench {
    fn new() -> Self {
        let bench = Self(tempfile::tempdir().unwrap());
        bench.write(GOOD, "(component)\n(component)\n");
        bench.write(
            WRONG,
            "(module (func (export \"f\") (result i32) i32.const 1))\n\
             (assert_return (invoke \"f\") (i32.const 2))\n\
             (assert_return (invoke \"f\") (i32.const 1))\n",
        );
        bench.write(LATER, "(component (type (map string u32)))\n");
        bench.write(FINE, program(0));
        bench.write(FAILS, program(1));
        bench.write(EXIT, r#"{"exit_code": 1}"#);
        bench.write(SUPPORT, EXPECTED);
        fs::create_dir(bench.at("records")).unwrap();
        bench.record();
        bench
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0.path().join(path)
    }

    fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
        let path = self.at(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn change(&self, path: &str, from: &str, to: &str) {
        let text = fs::read_to_string(self.at(path)).unwrap();
        assert!(text.contains(from), "{path} has no {from:?}");
        fs::write(self.at(path), text.replacen(from, to, 1)).unwrap();
    }

    fn git(&self, checkout: &str, args: &[&str]) -> String {
        let mut git = Command::new("git");
        git.current_dir(self.at(checkout));
        for setting in [
            "user.name=test",
            "user.email=test@localhost",
            "commit.gpgsign=false",
        ] {
            git.args(["-c", setting]);
        }
        done(git.args(args))
    }

    fn record(&self) {
        for checkout in ["component-model", "wasi-testsuite"] {
            self.git(checkout, &["init", "--quiet"]);
            self.git(checkout, &["add", "--all"]);
            self.git(
                checkout,
                &["commit", "--quiet", "--allow-empty", "--message=cases"],
            );
        }
        let mut command = driver();
        command
            .arg("record")
            .arg(self.at("."))
            .arg(self.at("records"));
        done(command.args(["component", "wasi-0.3"]));
    }

    fn run(&self, options: &[&str]) -> (Option<i32>, String) {
        let mut command = driver();
        command
            .arg("run")
            .arg(self.at("."))
            .args(["component", "wasi-0.3"]);
        command.arg("--inventories").arg(self.at("records"));
        command.arg("--support").arg(self.at(SUPPORT));
        let output = command.args(options).output().unwrap();
        (output.status.code(), said(&output))
    }
}

#[test]
fn results_that_match_the_records_pass_and_are_reported() {
    let bench = Bench::new();
    let report = bench.at("report.json");
    let (code, text) = bench.run(&["--report", report.to_str().unwrap()]);
    assert_eq!(code, Some(0), "{text}");
    for line in [
        "component: 3 cases, 1 passed, 1 failed, 1 unsupported (6 checks, 2 not met)",
        "component wrong: failed: one is not two",
        "component later: unsupported (needs component-model-map): maps are gated",
        "holds: the script (1 cases)",
        "holds: the programs (2 cases)",
        "no claim covers 2 cases of component",
    ] {
        assert!(text.contains(line), "{line}\n{text}");
    }

    let report: Value = serde_json::from_slice(&fs::read(report).unwrap()).unwrap();
    let head = bench.git("component-model", &["rev-parse", "HEAD"]);
    assert_eq!(report["sources"][0]["revision"], head.trim());
    for key in ["build", "version", "wasmtime", "target", "backend"] {
        assert!(report["host"][key].is_string(), "{key}");
    }
    let results = report["results"].as_array().unwrap();
    let of = |case: &str| results.iter().find(|row| row["case"] == case).unwrap();
    assert_eq!(of("wrong")["expected"], "failed");
    assert_eq!(of("wrong")["outcome"], "failed");
    assert_eq!(of("wrong")["claimed"], false);
    assert_eq!(of("fails")["world"], "wasi:cli/command@0.2");
    assert!(
        of("fails")["component"]
            .as_str()
            .unwrap()
            .starts_with("sha256:")
    );
}

type Change = (&'static str, fn(&Bench), i32, &'static str);

fn each_is_noticed(changes: &[Change]) {
    for (what, change, code, line) in changes {
        let bench = Bench::new();
        change(&bench);
        let (ended, text) = bench.run(&[]);
        assert!(
            ended == Some(*code) && text.contains(line),
            "{what}: {ended:?}\n{text}"
        );
    }
}

#[test]
fn a_suite_that_is_not_as_recorded_is_noticed() {
    each_is_noticed(&[
        (
            "a missing script",
            |bench| fs::remove_file(bench.at(GOOD)).unwrap(),
            1,
            "component good: expected passed, got absent",
        ),
        (
            "a missing program",
            |bench| fs::remove_file(bench.at(FINE)).unwrap(),
            1,
            "FALSE: the programs (1 of 2 cases did not pass)",
        ),
        (
            "a changed script",
            |bench| bench.change(GOOD, "(component)", "(component )"),
            1,
            "component good: expected passed, got changed",
        ),
        (
            "a changed description",
            |bench| bench.change(EXIT, "1", "0"),
            1,
            "wasi-0.3 fails: expected passed, got changed",
        ),
        (
            "a script nobody recorded",
            |bench| bench.write(NEW, "(component)"),
            1,
            "component test/new.wast is not in the inventory",
        ),
        (
            "an inventory cut short",
            |bench| {
                let text = fs::read(bench.at(RECORD)).unwrap();
                bench.write(RECORD, &text[..text.len() / 2]);
            },
            2,
            "the component inventory is damaged",
        ),
        (
            "an inventory of no revision",
            |bench| bench.change(RECORD, "# revision ", "# "),
            2,
            "it names no revision",
        ),
    ]);
}

#[test]
fn a_result_that_is_not_as_recorded_is_noticed() {
    each_is_noticed(&[
        (
            "a pass where a failure is known",
            |bench| {
                bench.change(WRONG, "(i32.const 2)", "(i32.const 1)");
                bench.record();
            },
            1,
            "component wrong: expected failed, got passed",
        ),
        (
            "a failure where a pass was claimed",
            |bench| {
                bench.change(GOOD, "(component)", "(invoke \"nothing\")");
                bench.record();
            },
            1,
            "FALSE: the script (1 of 1 cases did not pass)",
        ),
        (
            "a failure somewhere else",
            |bench| {
                bench.change(WRONG, "(i32.const 2)", "(i32.const 1)");
                bench.change(
                    WRONG,
                    "(i32.const 1))\n(assert",
                    "(i32.const 1))\n\n(assert",
                );
                bench.change(
                    WRONG,
                    "\n\n(assert_return (invoke \"f\") (i32.const 1))",
                    "\n\n(assert_return (invoke \"f\") (i32.const 3))",
                );
                bench.record();
            },
            1,
            "component wrong: expected failures at 2, got them at 4",
        ),
        (
            "a need for something else",
            |bench| bench.change(SUPPORT, "component-model-map", "component-model-gc"),
            1,
            "expected it to need component-model-gc, but it needs component-model-map",
        ),
        (
            "a program that ends another way",
            |bench| {
                bench.change(EXIT, "1", "0");
                bench.record();
            },
            1,
            "wasi-0.3 fails: expected passed, got failed",
        ),
    ]);
}

#[test]
fn a_claim_the_records_do_not_bear_out_is_noticed() {
    each_is_noticed(&[
        (
            "a claim over a known failure",
            |bench| bench.change(SUPPORT, "\"good\"]", "\"*\"]"),
            1,
            "claim \"the script\" covers component wrong, listed as failed: one is not two",
        ),
        (
            "a claim over no case",
            |bench| bench.change(SUPPORT, "\"good\"]", "\"goood\"]"),
            1,
            "claim \"the script\" rests on component goood, which is not in the inventory",
        ),
        (
            "a claim over no suite",
            |bench| bench.change(SUPPORT, "\"wasi-0.3\"", "\"wasi-0.4\""),
            1,
            "claim \"the programs\" names no suite: wasi-0.4",
        ),
        (
            "a known failure of no case",
            |bench| bench.change(SUPPORT, "[\"wrong\"]", "[\"wrong\", \"wronger\"]"),
            1,
            "component wronger is not in the inventory",
        ),
        (
            "a case known twice",
            |bench| bench.change(SUPPORT, "[\"later\"]", "[\"later\", \"wrong\"]"),
            1,
            "component wrong is listed twice",
        ),
        (
            "a pass listed as known",
            |bench| bench.change(SUPPORT, "\"failed\"", "\"passed\""),
            1,
            "component wrong is listed as passing",
        ),
        (
            "a damaged support file",
            |bench| bench.change(SUPPORT, "why = ", "whý = "),
            2,
            "the support file is damaged",
        ),
    ]);
}

#[test]
fn cases_that_did_not_run_support_no_claim() {
    let bench = Bench::new();
    let (code, text) = bench.run(&["--without", "luck"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.contains("component good: skipped: needs luck, which this machine lacks"),
        "{text}"
    );
    assert!(
        text.contains("not disproved: the script (only 0 cases ran)"),
        "{text}"
    );
    assert!(text.contains("holds: the programs (2 cases)"), "{text}");
    let (code, text) = bench.run(&["--without", "skill"]);
    assert_eq!(code, Some(2), "{text}");
    let (code, text) = bench.run(&["--case", "fine"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(
        text.contains("not disproved: the programs (only 1 cases ran)"),
        "{text}"
    );
}

#[test]
fn a_case_that_hangs_ends_at_the_limit() {
    let bench = Bench::new();
    bench.write(
        NEW,
        "(module (func (export \"f\") (loop (br 0))))\n(invoke \"f\")\n",
    );
    bench.record();
    let (code, text) = bench.run(&["--case", "new", "--seconds", "2"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("component new: expected passed, got timed out"),
        "{text}"
    );
}

#[cfg(unix)]
#[test]
fn a_case_that_dies_is_told_from_one_that_fails() {
    let bench = Bench::new();
    bench.write(
        NEW,
        "(module (func (export \"f\") (loop (br 0))))\n(invoke \"f\")\n",
    );
    bench.record();
    let output = Command::new("sh")
        .args([
            "-c",
            "ulimit -t 2; exec \"$0\" \"$@\"",
            env!("CARGO_BIN_EXE_graphshell-wasm-tests"),
        ])
        .args([
            "run",
            bench.0.path().to_str().unwrap(),
            "component",
            "--case",
            "new",
        ])
        .args(["--inventories", bench.at("records").to_str().unwrap()])
        .args(["--support", bench.at(SUPPORT).to_str().unwrap()])
        .output()
        .unwrap();
    let text = said(&output);
    assert_eq!(output.status.code(), Some(1), "{text}");
    assert!(
        text.contains("component new: expected passed, got crashed"),
        "{text}"
    );
}

#[cfg(unix)]
#[test]
fn a_run_that_leaves_something_behind_is_noticed() {
    use std::os::unix::fs::PermissionsExt as _;

    let bench = Bench::new();
    let home = FINE.rsplit_once('/').unwrap().0;
    bench.write(&format!("{home}/fine.json"), r#"{"root": "fs"}"#);
    bench.write(&format!("{home}/fs/kept"), "as it was");
    bench.record();
    let stock = bench.at("stock");
    let run = |then: &str| {
        let find = "for arg; do case $arg in *::/) root=${arg%::/};; esac; done";
        fs::write(&stock, format!("#!/bin/sh\n{find}\n{then}\n")).unwrap();
        fs::set_permissions(&stock, fs::Permissions::from_mode(0o755)).unwrap();
        bench.run(&["--case", "fine", "--stock", stock.to_str().unwrap()])
    };
    let (code, text) = run("cat \"$root/kept\"");
    assert_eq!(code, Some(0), "{text}");
    for then in [
        "echo > \"$root/left\"",
        "echo > \"$root/kept\"",
        "rm \"$root/kept\"",
    ] {
        let (code, text) = run(then);
        assert_eq!(code, Some(1), "{text}");
        assert!(text.contains("the run left these changed: "), "{text}");
    }
}

#[test]
fn the_records_in_this_repository_agree() {
    let output = driver().arg("list").output().unwrap();
    assert!(output.status.success(), "{}", said(&output));
}
