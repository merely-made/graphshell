//! Ordinary rustc output, with no Graphshell SDK. See README for target setup.
use std::process::Command as Compiler;
use std::time::{Duration, Instant};

use wasi_host::{
    Artifact, Binding, Budget, Close, ClosePolicy, Command, Directory, Exit, Inputs, Role, RunBook,
    RunId,
};

fn compile(target: &str) -> Artifact {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("command.wasm");
    let status = Compiler::new("rustc")
        .args([
            "--edition=2021",
            "--target",
            target,
            "-O",
            "-Cstrip=debuginfo",
        ])
        .arg("tests/guests/command.rs")
        .arg("-o")
        .arg(&path)
        .status()
        .unwrap();
    assert!(status.success(), "install the {target} rust-std target");
    let bytes = std::fs::read(path).unwrap();
    let artifact = Artifact::inspect(&bytes).unwrap();
    assert_eq!(artifact.original(), bytes);
    assert_eq!(
        artifact.identity().adapter.is_some(),
        target == "wasm32-wasip1"
    );
    assert_eq!(
        artifact.role(),
        if target.ends_with("p3") {
            Role::Command03
        } else {
            Role::Command02
        }
    );
    artifact
}

fn input(mode: &str) -> Inputs {
    Inputs {
        args: vec!["command".into(), mode.into()],
        ..Inputs::default()
    }
}

fn start(book: &mut RunBook, artifact: &Artifact, input: Inputs) -> RunId {
    let cmd = Command::prepare(artifact).unwrap();
    let binding = Binding::for_inputs(cmd.identity(), &input);
    let mut budget = Budget::interactive();
    budget.epoch_deadline_ticks = 4000;
    book.launch(cmd, binding, input, budget, |_, _| true)
        .unwrap()
}

fn roundtrip(target: &str) {
    let artifact = compile(target);
    let mut book = RunBook::default();
    let mut inputs = input("echo");
    let bytes = b"\0\xffGraphshell\n";
    inputs.stdin = bytes.to_vec();
    inputs
        .environment
        .push(("LABEL".into(), "diagnostic".into()));
    let id = start(&mut book, &artifact, inputs);
    let result = book.wait(id).unwrap();
    assert_eq!(result.exit, Some(Exit::Code(0)));
    assert_eq!(result.stdout, bytes);
    assert_eq!(result.stderr, b"diagnostic");
    let other = start(&mut book, &artifact, input("exit"));
    // The standard Preview 1 command adapter lowers proc_exit to the
    // success/error variant of wasi:cli/exit. Only direct targets here
    // use exit-with-code and preserve the original numeric status.
    let status = if artifact.identity().adapter.is_some() {
        1
    } else {
        17
    };
    assert_eq!(book.wait(other).unwrap().exit, Some(Exit::Code(status)));
}

#[test]
fn rust_wasip2() {
    roundtrip("wasm32-wasip2");
}

#[test]
#[ignore = "requires rustup target add wasm32-wasip1"]
fn rust_wasip1() {
    roundtrip("wasm32-wasip1");
}

#[test]
#[ignore = "requires rustup target add wasm32-wasip3"]
fn rust_wasip3() {
    roundtrip("wasm32-wasip3");
}

#[test]
fn only_a_new_run_can_write_again() {
    let temp = tempfile::tempdir().unwrap();
    let count = temp.path().join("count");
    let artifact = compile("wasm32-wasip2");
    let mut book = RunBook::default();
    let mut inputs = input("write");
    inputs.directories.push(Directory {
        host: temp.path().into(),
        guest: "/output".into(),
        writable: false,
    });
    let denied = start(&mut book, &artifact, inputs.clone());
    assert_eq!(book.wait(denied).unwrap().exit, Some(Exit::Code(7)));
    assert!(!count.exists());
    inputs.directories[0].writable = true;
    let id = start(&mut book, &artifact, inputs.clone());
    let first = book.attach(id, |_| true).unwrap();
    let second = book.attach(id, |_| true).unwrap();
    assert_eq!(book.wait(id).unwrap().exit, Some(Exit::Code(0)));
    for view in [first, second] {
        assert_eq!(book.read(view).unwrap().exit, Some(Exit::Code(0)));
        assert_eq!(book.close(view, ClosePolicy::Ask), Some(Close::Closed));
    }
    let restored = book.attach(id, |_| true).unwrap();
    assert_eq!(book.read(restored).unwrap().exit, Some(Exit::Code(0)));
    assert_eq!(std::fs::read(&count).unwrap(), b"x");
    let next = start(&mut book, &artifact, inputs);
    assert_ne!(next, id);
    assert_eq!(book.wait(next).unwrap().exit, Some(Exit::Code(0)));
    assert_eq!(std::fs::read(count).unwrap(), b"xx");
}

#[test]
fn live_input_survives_detaching_the_writer_until_explicit_eof() {
    let artifact = compile("wasm32-wasip2");
    let mut book = RunBook::default();
    let mut inputs = input("echo");
    inputs.live_stdin = true;
    let id = start(&mut book, &artifact, inputs);
    let first = book.attach(id, |_| true).unwrap();
    assert!(book.focus_input(first));
    assert_eq!(book.write(first, b"abc").unwrap(), 3);
    assert_eq!(
        book.close(first, ClosePolicy::KeepLocal),
        Some(Close::Closed)
    );
    let second = book.attach(id, |_| true).unwrap();
    assert!(book.focus_input(second));
    assert!(book.write(first, b"stale").is_err());
    assert!(!book.end_input(first));
    assert_eq!(book.write(second, b"def").unwrap(), 3);
    assert!(book.end_input(second));
    assert!(!book.focus_input(second));
    let finish = book.wait(id).unwrap();
    assert_eq!(finish.exit, Some(Exit::Code(0)));
    assert_eq!(finish.stdout, b"abcdef");
}

#[test]
fn stop_interrupts_a_real_wait() {
    let artifact = compile("wasm32-wasip2");
    let mut book = RunBook::default();
    let id = start(&mut book, &artifact, input("wait"));
    let view = book.attach(id, |_| true).unwrap();
    let started = Instant::now();
    loop {
        let s = book.read(view).unwrap();
        assert_eq!(s.exit, None);
        if s.stdout == b"waiting" {
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(book.stop(id));
    assert_eq!(book.wait(id).unwrap().exit, Some(Exit::Cancelled));
}
