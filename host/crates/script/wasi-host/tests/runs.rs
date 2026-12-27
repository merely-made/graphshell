use std::time::{Duration, Instant};
use wasi_host::{
    Artifact, Binding, Budget, Close, ClosePolicy, Command, Exit, Hash, HashFn, Inputs, RunBook,
    RunId,
};

fn component(body: &str) -> Vec<u8> {
    wat::parse_str(format!(
        r#"(component
        (core module $m (func (export "run") (result i32) {body}))
        (core instance $i (instantiate $m))
        (func $run (result (result)) (canon lift (core func $i "run")))
        (instance $cmd (export "run" (func $run)))
        (export "wasi:cli/run@0.2.0" (instance $cmd))
    )"#
    ))
    .unwrap()
}

fn command(body: &str) -> Command {
    Command::prepare(&Artifact::inspect(&component(body)).unwrap()).unwrap()
}

fn start(book: &mut RunBook, body: &str) -> RunId {
    let cmd = command(body);
    let input = Inputs::default();
    let key = Binding::for_inputs(cmd.identity(), &input);
    let mut budget = Budget::interactive();
    budget.epoch_deadline_ticks = 2000;
    book.launch(cmd, key, input, budget, |_, _| true).unwrap()
}

#[test]
fn entry_must_match_even_if_the_label_matches() {
    for wat in [
        r#"(component (instance $i) (export "wasi:cli/run@0.2.0" (instance $i)))"#,
        r#"(component
            (import "ungranted" (func $f (result (result))))
            (instance $i (export "run" (func $f)))
            (export "wasi:cli/run@0.2.0" (instance $i)))"#,
    ] {
        let bytes = wat::parse_str(wat).unwrap();
        let artifact = Artifact::inspect(&bytes).unwrap();
        assert!(Command::prepare(&artifact).is_err());
    }
}

/// The key as `bind` printed it before 2026-12-22, for a component without an adapter.
fn first_version_key(component: &[u8], args: &[&str]) -> String {
    let mut hash = blake3::Hasher::new_derive_key("Graphshell WASI command binding v1");
    let mut field = |tag: u8, bytes: &[u8]| {
        hash.update(&[tag]);
        hash.update(&(bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    };
    let digest = blake3::hash(component);
    field(0, digest.as_bytes());
    field(1, digest.as_bytes());
    field(13, b"wasi:cli/run@0.2");
    for arg in args {
        field(5, arg.as_bytes());
    }
    field(8, b"");
    field(12, &[0]);
    hash.finalize().to_string()
}

#[test]
fn a_binding_saved_with_blake3_still_launches_only_its_own_command() {
    let bytes = component("i32.const 0");
    let input = Inputs {
        args: vec!["tool".into()],
        ..Inputs::default()
    };
    let saved = Binding(Hash::parse(&first_version_key(&bytes, &["tool"])).unwrap());
    let cmd = command("i32.const 0");
    assert!(cmd.is_bound_by(saved, &input));
    assert!(!cmd.is_bound_by(saved, &Inputs::default()));
    assert!(!command("i32.const 1").is_bound_by(saved, &input));

    let current = Binding::for_inputs(cmd.identity(), &input);
    assert_eq!(current.0.func(), HashFn::Sha256);
    assert!(cmd.is_bound_by(current, &input));
    RunBook::default()
        .launch(cmd, saved, input, Budget::interactive(), |_, _| true)
        .unwrap();
}

#[test]
fn saved_launch_rechecks_artifact_inputs_and_authority() {
    let mut book = RunBook::default();
    let input = Inputs::default();
    let cmd = command("i32.const 0");
    let pin = Binding::for_inputs(cmd.identity(), &input);
    let changed = Inputs {
        args: vec!["other".into()],
        ..Inputs::default()
    };
    assert!(
        book.launch(cmd, pin, changed, Budget::interactive(), |_, _| true)
            .is_err()
    );
    assert!(
        book.launch(
            command("i32.const 1"),
            pin,
            input.clone(),
            Budget::interactive(),
            |_, _| true
        )
        .is_err()
    );
    assert!(
        book.launch(
            command("i32.const 0"),
            pin,
            input.clone(),
            Budget::interactive(),
            |_, _| false
        )
        .is_err()
    );
    assert_eq!(book.runs().count(), 0);
    let id = book
        .launch(
            command("i32.const 0"),
            pin,
            input,
            Budget::interactive(),
            |_, _| true,
        )
        .unwrap();
    assert_eq!(book.wait(id).unwrap().exit, Some(Exit::Code(0)));
}

#[test]
fn closing_and_reattaching_cannot_spawn_or_retarget() {
    let mut book = RunBook::default();
    let id = start(&mut book, "(loop br 0) unreachable");
    let view = book.attach(id, |_| true).unwrap();
    assert_eq!(book.close(view, ClosePolicy::Ask), Some(Close::Choose));
    let second = book.attach(id, |_| true).unwrap();
    assert_ne!(view, second);
    // While the question was open another view attached. Do not kill its run.
    assert_eq!(book.close(view, ClosePolicy::Stop), Some(Close::Closed));
    assert!(book.read(view).is_none());
    assert_eq!(
        book.close(second, ClosePolicy::KeepLocal),
        Some(Close::Closed)
    );
    assert_eq!(book.runs().count(), 1);
    assert!(!book.forget(id));
    assert!(book.attach(id, |_| false).is_none());
    let restored = book.attach(id, |_| true).unwrap();
    assert_eq!(book.read(restored).unwrap().exit, None);
    std::thread::sleep(Duration::from_millis(25));
    let now = Instant::now();
    assert_eq!(
        book.close(restored, ClosePolicy::Stop),
        Some(Close::StopRequested)
    );
    assert_eq!(book.wait(id).unwrap().exit, Some(Exit::Cancelled));
    assert!(now.elapsed() < Duration::from_secs(5));
    assert!(book.forget(id));
    assert!(book.attach(id, |_| true).is_none());
    assert_eq!(book.runs().count(), 0);
}

#[test]
fn terminal_result_is_retained_and_failures_stay_distinct() {
    let mut book = RunBook::default();
    let trapped = start(&mut book, "unreachable");
    let normal = start(&mut book, "i32.const 1");
    assert!(matches!(
        book.wait(trapped).unwrap().exit,
        Some(Exit::Failed(_))
    ));
    assert_eq!(book.wait(normal).unwrap().exit, Some(Exit::Code(1)));
    let view = book.attach(normal, |_| true).unwrap();
    assert_eq!(book.read(view).unwrap().exit, Some(Exit::Code(1)));
    assert_eq!(book.close(view, ClosePolicy::Ask), Some(Close::Closed));
    assert!(book.forget(normal));
}
