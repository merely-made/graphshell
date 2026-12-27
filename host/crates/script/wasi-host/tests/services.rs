//! Requests a service answers, and the ones it sends.
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::process::Command as Program;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use bytes::Bytes;
use wasi_host::http::Request;
use wasi_host::{
    Answer, Artifact, Binding, Budget, Command, End, Exit, Inputs, Network, REQUESTS_AT_ONCE,
    RequestId, Role, RunBook, RunId, Service, Sockets,
};

fn built() -> &'static Path {
    static BUILT: OnceLock<PathBuf> = OnceLock::new();
    BUILT.get_or_init(|| {
        let guest = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/guests/service");
        let mut cargo = Program::new("cargo");
        cargo.current_dir(&guest).args([
            "build",
            "--release",
            "--target",
            "wasm32-wasip2",
            "--target-dir",
            "target",
        ]);
        for (name, _) in std::env::vars_os() {
            let name = name.to_string_lossy();
            if name.starts_with("CARGO") && name != "CARGO_HOME" || name.starts_with("RUST") {
                cargo.env_remove(&*name);
            }
        }
        assert!(
            cargo.status().unwrap().success(),
            "install the wasm32-wasip2 target"
        );
        guest.join("target/wasm32-wasip2/release/service.wasm")
    })
}

fn artifact() -> &'static Artifact {
    static READ: OnceLock<Artifact> = OnceLock::new();
    READ.get_or_init(|| {
        let artifact = Artifact::inspect(&std::fs::read(built()).unwrap()).unwrap();
        assert_eq!(artifact.role(), Role::Service03);
        artifact
    })
}

fn budget() -> Budget {
    let mut budget = Budget::interactive();
    budget.epoch_deadline_ticks = 6000;
    budget
}

fn serve_with(book: &mut RunBook, network: Network, budget: Budget, at_once: usize) -> RunId {
    let service = Service::prepare(artifact()).unwrap();
    let inputs = Inputs {
        network,
        ..Inputs::default()
    };
    let key = Binding::for_inputs(service.identity(), &inputs);
    book.serve(service, key, inputs, budget, at_once, |_, _| true)
        .unwrap()
}

fn serve(book: &mut RunBook, network: Network) -> RunId {
    serve_with(book, network, budget(), REQUESTS_AT_ONCE)
}

fn get(path: &str) -> Request<Bytes> {
    Request::get(path)
        .header("host", "service.test")
        .body(Bytes::new())
        .unwrap()
}

fn until(book: &mut RunBook, id: RequestId, enough: impl Fn(&Answer) -> bool) -> Answer {
    let started = Instant::now();
    loop {
        let answer = book.answer(id, 0).unwrap();
        if enough(&answer) {
            return answer;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "{answer:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn whole(book: &mut RunBook, id: RequestId) -> Answer {
    until(book, id, |answer| answer.end.is_some())
}

/// Counts what reaches it and gives every caller the same answer, then hangs
/// up unless it `holds` its callers.
fn site_holding(answer: &str, holds: bool) -> (SocketAddr, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (count, answer) = (Arc::new(AtomicUsize::new(0)), answer.to_owned());
    let counted = count.clone();
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for mut caller in listener.incoming().flatten() {
            let mut lines = BufReader::new(&caller).lines();
            while lines
                .next()
                .is_some_and(|line| line.is_ok_and(|line| !line.is_empty()))
            {}
            counted.fetch_add(1, Ordering::SeqCst);
            let _ = caller.write_all(answer.as_bytes());
            if holds {
                held.push(caller);
            }
        }
    });
    (address, count)
}

fn site(answer: &str) -> (SocketAddr, Arc<AtomicUsize>) {
    site_holding(answer, false)
}

fn hello() -> (SocketAddr, Arc<AtomicUsize>) {
    site("HTTP/1.1 200 OK\r\ncontent-length: 5\r\nconnection: close\r\n\r\nhello")
}

fn requests_to(address: SocketAddr) -> Network {
    Network {
        requests: vec![format!("http://{address}").parse().unwrap()],
        ..Network::default()
    }
}

fn fetch(address: SocketAddr) -> Request<Bytes> {
    let mut request = get("/fetch");
    let to = format!("http://{address}/x").parse().unwrap();
    request.headers_mut().insert("x-to", to);
    request
}

#[test]
fn a_request_carries_its_parts_and_answers_come_apart() {
    let mut book = RunBook::default();
    let run = serve(&mut book, Network::default());
    let ask = |body: &'static str, note: &str| {
        Request::post("http://service.test/echo")
            .header("x-ask", note)
            .body(Bytes::from_static(body.as_bytes()))
            .unwrap()
    };
    let first = book.ask(run, ask("one", "a")).unwrap();
    let second = book.ask(run, ask("two", "b")).unwrap();
    assert_ne!(first, second);
    for (id, body, note) in [(second, "two", "b"), (first, "one", "a")] {
        let answer = whole(&mut book, id);
        assert_eq!(answer.end, Some(End::Complete));
        assert_eq!(answer.status.unwrap(), 200);
        assert_eq!(answer.body, body.as_bytes());
        assert_eq!(answer.headers["x-ask"], note);
        assert_eq!(answer.headers["x-method"], "Method::Post");
        assert_eq!(book.answer(id, 1).unwrap().body, &body.as_bytes()[1..]);
    }
    let view = book.attach(run, |_| true).unwrap();
    assert_eq!(
        book.read(view).unwrap().stdout,
        b"asked for /echo\nasked for /echo\n"
    );
}

#[test]
fn a_service_is_not_a_command_and_a_command_takes_no_requests() {
    assert!(Command::prepare(artifact()).is_err());
    let command = wat::parse_str(
        r#"(component
        (core module $m (func (export "run") (result i32) i32.const 0))
        (core instance $i (instantiate $m))
        (func $run (result (result)) (canon lift (core func $i "run")))
        (instance $cmd (export "run" (func $run)))
        (export "wasi:cli/run@0.2.0" (instance $cmd)))"#,
    )
    .unwrap();
    let command = Artifact::inspect(&command).unwrap();
    assert!(Service::prepare(&command).is_err());
    let command = Command::prepare(&command).unwrap();
    let key = Binding::for_inputs(command.identity(), &Inputs::default());
    let mut book = RunBook::default();
    let run = book
        .launch(command, key, Inputs::default(), budget(), |_, _| true)
        .unwrap();
    assert!(book.ask(run, get("/echo")).is_err());
}

#[test]
fn a_saved_binding_is_rechecked_before_a_service_opens() {
    let mut book = RunBook::default();
    let (address, count) = hello();
    let granted = Inputs {
        network: requests_to(address),
        ..Inputs::default()
    };
    let service = || Service::prepare(artifact()).unwrap();
    let key = Binding::for_inputs(service().identity(), &granted);
    let mut open =
        |inputs, allowed| book.serve(service(), key, inputs, budget(), 1, |_, _| allowed);
    assert!(open(Inputs::default(), true).is_err());
    assert!(open(granted.clone(), false).is_err());
    assert!(open(granted, true).is_ok());
    assert_eq!(count.load(Ordering::SeqCst), 0);
}

#[test]
fn one_granted_request_is_sent_once_however_often_it_is_read() {
    let (address, count) = hello();
    let mut book = RunBook::default();
    let run = serve(&mut book, requests_to(address));
    let views = [
        book.attach(run, |_| true).unwrap(),
        book.attach(run, |_| true).unwrap(),
    ];
    assert_eq!(count.load(Ordering::SeqCst), 0);
    let id = book.ask(run, fetch(address)).unwrap();
    for _ in 0..3 {
        assert_eq!(whole(&mut book, id).body, b"hello");
    }
    for view in views {
        assert_eq!(book.read(view).unwrap().stdout, b"asked for /fetch\n");
    }
    assert_eq!(count.load(Ordering::SeqCst), 1);
    let again = book.ask(run, fetch(address)).unwrap();
    assert_eq!(whole(&mut book, again).body, b"hello");
    assert_eq!(count.load(Ordering::SeqCst), 2);
}

#[test]
fn a_request_needs_its_own_grant() {
    let (address, count) = hello();
    let anywhere = Sockets {
        remote: vec!["*:*".parse().unwrap()],
        local: vec!["*:*".parse().unwrap()],
    };
    let sockets = Network {
        tcp: anywhere.clone(),
        udp: anywhere,
        requests: vec!["http://127.0.0.1".parse().unwrap()],
    };
    for network in [Network::default(), sockets] {
        let mut book = RunBook::default();
        let run = serve(&mut book, network);
        let id = book.ask(run, fetch(address)).unwrap();
        let answer = whole(&mut book, id);
        assert_eq!(answer.status, None);
        assert!(
            matches!(&answer.end, Some(End::Failed(why)) if why.contains("HttpRequestDenied")),
            "{answer:?}"
        );
    }
    assert_eq!(count.load(Ordering::SeqCst), 0);
}

#[test]
fn a_redirect_is_handed_back_not_followed() {
    let (target, reached) = hello();
    let (address, count) = site(&format!(
        "HTTP/1.1 302 Found\r\nlocation: http://{target}/\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
    ));
    let mut book = RunBook::default();
    let run = serve(&mut book, requests_to(address));
    let id = book.ask(run, fetch(address)).unwrap();
    let answer = whole(&mut book, id);
    assert_eq!(answer.status.unwrap(), 302);
    assert_eq!(answer.headers["location"], format!("http://{target}/"));
    assert_eq!([&count, &reached].map(|n| n.load(Ordering::SeqCst)), [1, 0]);
}

#[test]
fn only_so_many_requests_are_open_at_a_time() {
    let part = "HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nh";
    let (address, count) = site_holding(part, true);
    let mut book = RunBook::default();
    let mut small = budget();
    small.handles = 16;
    let run = serve_with(&mut book, requests_to(address), small, 1);
    let mut request = fetch(address);
    *request.uri_mut() = "/hoard".parse().unwrap();
    let id = book.ask(run, request).unwrap();
    let answer = whole(&mut book, id);
    assert_eq!(answer.end, Some(End::Complete), "{answer:?}");
    assert_eq!(answer.headers["x-held"], "16", "{answer:?}");
    assert_eq!(answer.headers["x-why"], "ErrorCode::ConnectionLimitReached");
    assert_eq!(count.load(Ordering::SeqCst), 16);
}

#[test]
fn cancelling_one_answer_leaves_the_rest_alone() {
    let mut book = RunBook::default();
    let run = serve(&mut book, Network::default());
    let [held, other] = [(); 2].map(|()| book.ask(run, get("/drip")).unwrap());
    for id in [held, other] {
        until(&mut book, id, |answer| answer.body == b"drip");
    }
    assert!(book.cancel(held));
    let answer = whole(&mut book, held);
    assert_eq!(
        (answer.end, &answer.body[..]),
        (Some(End::Cancelled), &b"drip"[..])
    );
    assert!(!book.cancel(held));
    assert_eq!(book.answer(other, 0).unwrap().end, None);
    let after = book.ask(run, get("/echo")).unwrap();
    assert_eq!(whole(&mut book, after).end, Some(End::Complete));
}

#[test]
fn a_failure_ends_one_request() {
    let mut book = RunBook::default();
    let run = serve(&mut book, Network::default());
    let asked = ["/trap", "/refuse", "/echo"].map(|path| book.ask(run, get(path)).unwrap());
    let ends = asked.map(|id| whole(&mut book, id).end.unwrap());
    assert!(
        matches!(&ends[0], End::Failed(why) if why.contains("unreachable")),
        "{ends:?}"
    );
    assert!(
        matches!(&ends[1], End::Failed(why) if why.contains("Denied")),
        "{ends:?}"
    );
    assert_eq!(ends[2], End::Complete);
    assert_eq!(book.status(run), Some(None));
}

#[test]
fn a_long_answer_stops_at_the_limit() {
    let mut book = RunBook::default();
    let mut small = budget();
    small.transfer_bytes = 1 << 20;
    let run = serve_with(&mut book, Network::default(), small, 1);
    let id = book.ask(run, get("/flood")).unwrap();
    let answer = whole(&mut book, id);
    assert!(matches!(&answer.end, Some(End::Failed(why)) if why.contains("longer than")));
    assert!(!answer.body.is_empty() && answer.body.len() <= small.transfer_bytes);
}

#[test]
fn a_service_holds_only_so_many_requests() {
    let mut book = RunBook::default();
    let run = serve_with(&mut book, Network::default(), budget(), 1);
    let first = book.ask(run, get("/drip")).unwrap();
    assert!(book.ask(run, get("/echo")).is_err());
    assert!(book.release(first));
    assert!(book.answer(first, 0).is_none());
    let started = Instant::now();
    let next = loop {
        if let Ok(next) = book.ask(run, get("/echo")) {
            break next;
        }
        assert!(started.elapsed() < Duration::from_secs(20));
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(whole(&mut book, next).end, Some(End::Complete));
}

#[test]
fn a_handler_may_work_on_after_its_answer() {
    let mut book = RunBook::default();
    let run = serve(&mut book, Network::default());
    let id = book.ask(run, get("/late")).unwrap();
    let answer = whole(&mut book, id);
    assert_eq!(
        (answer.status.unwrap().as_u16(), answer.handler),
        (204, None)
    );
    let answer = until(&mut book, id, |answer| answer.handler.is_some());
    assert_eq!(
        (answer.end, answer.handler),
        (Some(End::Complete), Some(End::Complete))
    );
    let view = book.attach(run, |_| true).unwrap();
    assert_eq!(
        book.read(view).unwrap().stdout,
        b"asked for /late\ndone late\n"
    );
}

#[test]
fn stopping_a_service_ends_its_requests_and_takes_no_more() {
    let mut book = RunBook::default();
    let (stopped, other) = (
        serve(&mut book, Network::default()),
        serve(&mut book, Network::default()),
    );
    let id = book.ask(stopped, get("/drip")).unwrap();
    until(&mut book, id, |answer| answer.body == b"drip");
    assert_eq!(book.status(stopped), Some(None));
    assert!(book.stop(stopped));
    assert!(book.ask(stopped, get("/echo")).is_err());
    assert_eq!(book.wait(stopped).unwrap().exit, Some(Exit::Cancelled));
    assert_eq!(book.answer(id, 0).unwrap().end, Some(End::Cancelled));
    let id = book.ask(other, get("/echo")).unwrap();
    assert_eq!(whole(&mut book, id).end, Some(End::Complete));
    assert!(book.forget(stopped));
    assert!(book.answer(id, 0).is_some());
}

#[test]
fn the_command_line_sends_one_request() {
    let (address, count) = hello();
    let ask = |before: &[&str], after: &[&str]| {
        let mut cli = Program::new(env!("CARGO_BIN_EXE_graphshell-wasi"));
        cli.args(["request", "--timeout-ms", "60000"])
            .args(before)
            .arg(built())
            .args(after);
        let output = cli.output().unwrap();
        let said = String::from_utf8(output.stderr).unwrap();
        (output.status.success(), output.stdout, said)
    };

    let to = format!("x-to=http://{address}/x");
    let fetch = ["--header", &to, "GET", "http://service.test/fetch"];
    let (complete, body, said) = ask(&fetch, &[]);
    assert!(!complete && body.is_empty(), "{said}");
    assert!(said.contains("HttpRequestDenied"), "{said}");
    assert_eq!(count.load(Ordering::SeqCst), 0);

    let (complete, body, said) = ask(&fetch, &["--http", &format!("http://{address}")]);
    assert!(complete, "{said}");
    assert_eq!(body, b"hello");
    assert!(
        said.starts_with("200 OK\n") && said.contains("asked for /fetch"),
        "{said}"
    );
    assert_eq!(count.load(Ordering::SeqCst), 1);

    let dir = tempfile::tempdir().unwrap();
    let sent = dir.path().join("sent");
    std::fs::write(&sent, [0, 255, 10]).unwrap();
    let echo = ["POST", "http://service.test/echo"];
    let (complete, body, said) = ask(&echo, &["--stdin", sent.to_str().unwrap()]);
    assert!(complete, "{said}");
    assert_eq!(body, [0, 255, 10]);
    assert!(said.contains("x-method: Method::Post"), "{said}");
}
