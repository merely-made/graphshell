use std::time::{Duration, Instant};

use wasi_host::{
    Artifact, Binding, Budget, Close, ClosePolicy, Command, Exit, Inputs, RunBook, RunId,
};

const OUT: &[u8] = b"\x00\xffab\n";
const ERR: &[u8] = b"err";

// Exercise the Preview 1 adapter and real WASI streams without a target toolchain.
fn launch(book: &mut RunBook, tail: &str) -> RunId {
    let bytes = wat::parse_str(format!(
        r#"(module
          (import "wasi_snapshot_preview1" "fd_write"
            (func $write (param i32 i32 i32 i32) (result i32)))
          (memory (export "memory") 1)
          (data (i32.const 64) "\00\ffab\0aerr")
          (func $send (param $fd i32) (param $ptr i32) (param $len i32)
            (i32.store (i32.const 0) (local.get $ptr))
            (i32.store (i32.const 4) (local.get $len))
            (drop (call $write (local.get $fd) (i32.const 0) (i32.const 1) (i32.const 8))))
          (func (export "_start")
            (call $send (i32.const 1) (i32.const 64) (i32.const 5))
            (call $send (i32.const 2) (i32.const 69) (i32.const 3))
            {tail}))"#,
    ))
    .unwrap();
    let command = Command::prepare(&Artifact::inspect(&bytes).unwrap()).unwrap();
    let inputs = Inputs {
        live_stdin: true,
        ..Inputs::default()
    };
    let binding = Binding::for_inputs(command.identity(), &inputs);
    let budget = Budget {
        transfer_bytes: 4096,
        epoch_deadline_ticks: 2000,
        ..Budget::interactive()
    };
    book.launch(command, binding, inputs, budget, |_, _| true)
        .unwrap()
}

#[test]
fn each_view_drains_both_streams_before_reporting_exit() {
    let mut book = RunBook::default();
    let id = launch(&mut book, "");
    let first = book.attach(id, |_| true).unwrap();
    let second = book.attach(id, |_| true).unwrap();
    let full = book.wait(id).unwrap();
    assert!(!book.input_open(first));
    assert_eq!(full.stdout, OUT);
    assert_eq!(full.stderr, ERR);
    assert!(!full.at_capacity);
    assert_eq!(book.status(id), Some(Some(Exit::Code(0))));

    let empty = book.read_next(first, 0).unwrap();
    assert!(empty.stdout.is_empty() && empty.stderr.is_empty());
    assert_eq!(empty.exit, None);
    let head = book.read_next(first, 2).unwrap();
    assert_eq!(head.stdout, &OUT[..2]);
    assert_eq!(head.stderr, &ERR[..2]);
    assert_eq!(head.exit, None);
    assert_eq!(book.read(first).unwrap().stdout, OUT);
    let other = book.read_next(second, 4).unwrap();
    assert_eq!(other.stdout, &OUT[..4]);
    assert_eq!(other.stderr, ERR);
    assert_eq!(other.exit, None);
    let end = book.read_next(first, usize::MAX).unwrap();
    assert_eq!(end.stdout, &OUT[2..]);
    assert_eq!(end.stderr, &ERR[2..]);
    assert_eq!(end.exit, full.exit);
    let end = book.read_next(second, 1).unwrap();
    assert_eq!(end.stdout, &OUT[4..]);
    assert!(end.stderr.is_empty());
    assert_eq!(end.exit, full.exit);
    let done = book.read_next(first, 1).unwrap();
    assert!(done.stdout.is_empty() && done.stderr.is_empty());
    assert_eq!(done.exit, full.exit);

    assert_eq!(book.close(first, ClosePolicy::Ask), Some(Close::Closed));
    assert!(book.read_next(first, 10).is_none());
    assert_eq!(book.close(second, ClosePolicy::Ask), Some(Close::Closed));
    let restored = book.attach(id, |_| true).unwrap();
    assert_eq!(book.read_next(restored, 10).unwrap().stdout, OUT);
    assert_eq!(book.close(restored, ClosePolicy::Ask), Some(Close::Closed));
    assert!(book.forget(id));
    assert_eq!(book.status(id), None);
}

#[test]
fn capacity_is_visible_on_short_reads_and_does_not_consume_the_other_stream() {
    let mut book = RunBook::default();
    let id = launch(
        &mut book,
        r#"
        (call $send (i32.const 2) (i32.const 128) (i32.const 4093))
        (call $send (i32.const 2) (i32.const 69) (i32.const 3))
        (call $send (i32.const 1) (i32.const 64) (i32.const 5))"#,
    );
    let view = book.attach(id, |_| true).unwrap();
    let full = book.wait(id).unwrap();
    assert!(full.at_capacity);
    assert_eq!(full.stdout, [OUT, OUT].concat());
    assert_eq!(full.stderr.len(), 4096);
    assert_eq!(&full.stderr[..3], ERR);
    let head = book.read_next(view, 11).unwrap();
    assert!(head.at_capacity);
    assert_eq!(head.stdout, full.stdout);
    assert_eq!(head.stderr, full.stderr[..11]);
    assert_eq!(head.exit, None);
    let rest = book.read_next(view, usize::MAX).unwrap();
    assert!(rest.at_capacity);
    assert!(rest.stdout.is_empty());
    assert_eq!(rest.stderr, full.stderr[11..]);
    assert_eq!(rest.exit, full.exit);
}

#[test]
fn running_views_poll_without_replay_and_stopping_revokes_the_writer() {
    let mut book = RunBook::default();
    let id = launch(&mut book, "(loop br 0)");
    let view = book.attach(id, |_| true).unwrap();
    assert!(book.input_open(view));
    assert!(book.write(view, b"not focused").is_err());
    assert!(book.focus_input(view));
    let other = book.attach(id, |_| true).unwrap();
    assert!(book.input_open(other));
    assert_eq!(book.write(view, b"x").unwrap(), 1);
    assert!(book.write(other, b"not focused").is_err());
    assert_eq!(book.close(other, ClosePolicy::Ask), Some(Close::Closed));
    assert!(!book.input_open(other));
    let start = Instant::now();
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    while stdout.len() < OUT.len() || stderr.len() < ERR.len() {
        assert_eq!(book.status(id), Some(None));
        let chunk = book.read_next(view, 2).unwrap();
        assert_eq!(chunk.exit, None);
        stdout.extend(chunk.stdout);
        stderr.extend(chunk.stderr);
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(stdout, OUT);
    assert_eq!(stderr, ERR);
    let idle = book.read_next(view, 16).unwrap();
    assert!(idle.stdout.is_empty() && idle.stderr.is_empty());
    assert_eq!(idle.exit, None);
    assert!(book.stop(id));
    assert!(!book.input_open(view));
    assert!(!book.focus_input(view));
    assert!(book.write(view, b"late").is_err());
    assert!(!book.end_input(view));
    assert_eq!(book.wait(id).unwrap().exit, Some(Exit::Cancelled));
    assert_eq!(book.read_next(view, 1).unwrap().exit, Some(Exit::Cancelled));
}
