//! Run upstream WASI Rust P3 cases against the same embedded host as the pane.
//! Supply the precompiled testsuite directory, not a stock runtime executable.
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use wasi_host::{Artifact, Binding, Budget, Close, ClosePolicy, Command, Exit, Inputs, RunBook};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    operations: Vec<Operation>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum Operation {
    Run {
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        env: BTreeMap<String, String>,
    },
    Read {
        id: String,
        payload: String,
    },
    Write {
        id: String,
        payload: String,
    },
    Wait {
        #[serde(default)]
        exit_code: i32,
    },
}

fn verify(name: &str, has_config: bool) {
    let root = PathBuf::from(std::env::var_os("WASI_P3_CASES").expect("set WASI_P3_CASES"));
    let path = root.join(format!("{name}.json"));
    let case: Case = if has_config || path.exists() {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    } else {
        serde_json::from_str(r#"{"operations":[{"type":"run"},{"type":"wait"}]}"#).unwrap()
    };
    let mut steps = case.operations.into_iter();
    let Some(Operation::Run { args, env }) = steps.next() else {
        panic!("expected run")
    };
    let file = format!("{name}.wasm");
    let artifact = Artifact::inspect(&std::fs::read(root.join(&file)).unwrap()).unwrap();
    let mut host = RunBook::default();
    let inputs = Inputs {
        args: std::iter::once(file).chain(args).collect(),
        environment: env.into_iter().collect(),
        live_stdin: steps
            .as_slice()
            .iter()
            .any(|s| matches!(s, Operation::Write { .. })),
        ..Inputs::default()
    };
    let mut budget = Budget::interactive();
    budget.epoch_deadline_ticks = 2000;
    let command = Command::prepare(&artifact).unwrap();
    let pin = Binding::for_inputs(command.identity(), &inputs);
    let run = host
        .launch(command, pin, inputs, budget, |_, i| {
            i.directories.is_empty()
        })
        .unwrap();
    let pane = host.attach(run, |_| true).unwrap();
    let mut finished = false;
    let (mut out, mut err) = (0, 0);
    for step in steps {
        assert!(!finished, "operations after wait");
        match step {
            Operation::Run { .. } => panic!("duplicate run"),
            Operation::Write { id, payload } => {
                assert_eq!(id, "stdin");
                assert!(host.focus_input(pane));
                let observer = host.attach(run, |_| true).unwrap();
                assert!(host.write(observer, b"wrong writer").is_err());
                assert_eq!(host.close(observer, ClosePolicy::Stop), Some(Close::Closed));
                assert_eq!(host.write(pane, payload.as_bytes()).unwrap(), payload.len());
            },
            Operation::Read { id, payload } => {
                let start = Instant::now();
                loop {
                    let s = host.read(pane).unwrap();
                    let (stream, cursor) = match id.as_str() {
                        "stdout" => (&s.stdout, &mut out),
                        "stderr" => (&s.stderr, &mut err),
                        _ => panic!("unexpected stream {id}"),
                    };
                    let end = *cursor + payload.len();
                    if stream.len() >= end {
                        assert_eq!(&stream[*cursor..end], payload.as_bytes());
                        *cursor = end;
                        break;
                    }
                    assert!(
                        s.exit.is_none() && start.elapsed() < Duration::from_secs(12),
                        "missing {id} bytes: {s:?}"
                    );
                    std::thread::sleep(Duration::from_millis(10));
                }
            },
            Operation::Wait { exit_code } => {
                let result = host.wait(run).unwrap();
                assert_eq!(result.exit, Some(Exit::Code(exit_code)), "{result:?}");
                finished = true;
            },
        }
    }
    assert!(finished, "case has no terminal expectation");
}

macro_rules! upstream {
    ($($case:ident: $config:literal),* $(,)?) => {$(
        #[test]
        #[ignore = "requires precompiled WebAssembly/wasi-testsuite in WASI_P3_CASES"]
        fn $case() { verify(&stringify!($case).replace('_', "-"), $config); }
    )*};
}

upstream! {
    cli_env: true,
    cli_exit: true,
    cli_stdio: false,
    cli_stdio_roundtrip: true,
    cli_stdout_flush: true,
    cli_terminal: false,
    run_with_err: true,
    monotonic_clock: false,
    wall_clock: false,
    random: false,
}
