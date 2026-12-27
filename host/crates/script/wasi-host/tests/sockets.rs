//! An ordinary Rust command's sockets, under the grants of one run.
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::process::Command as Compiler;
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use wasi_host::{
    Artifact, Binding, Budget, Command, Exit, Inputs, Network, RunBook, RunId, Snapshot, Sockets,
};

fn artifact() -> &'static Artifact {
    static BUILT: OnceLock<Artifact> = OnceLock::new();
    BUILT.get_or_init(|| {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("command.wasm");
        let status = Compiler::new("rustc")
            .args(["--edition=2021", "--target", "wasm32-wasip2", "-O"])
            .args(["tests/guests/command.rs", "-o"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success(), "install the wasm32-wasip2 target");
        Artifact::inspect(&std::fs::read(path).unwrap()).unwrap()
    })
}

fn start(book: &mut RunBook, args: [&str; 2], network: Network) -> RunId {
    let command = Command::prepare(artifact()).unwrap();
    let inputs = Inputs {
        args: ["command"]
            .into_iter()
            .chain(args)
            .map(str::to_owned)
            .collect(),
        network,
        ..Inputs::default()
    };
    let key = Binding::for_inputs(command.identity(), &inputs);
    let mut budget = Budget::interactive();
    budget.epoch_deadline_ticks = 6000;
    book.launch(command, key, inputs, budget, |_, _| true)
        .unwrap()
}

fn run(args: [&str; 2], network: Network) -> Snapshot {
    let mut book = RunBook::default();
    let id = start(&mut book, args, network);
    book.wait(id).unwrap()
}

fn to(reach: &str) -> Sockets {
    Sockets {
        remote: vec![reach.parse().unwrap()],
        local: Vec::new(),
    }
}

fn tcp(reach: &str) -> Network {
    Network {
        tcp: to(reach),
        ..Network::default()
    }
}

fn udp(reach: &str) -> Network {
    Network {
        udp: to(reach),
        ..Network::default()
    }
}

/// Answers "pong" to a caller's "ping", and says who called.
fn peer() -> (SocketAddr, Receiver<SocketAddr>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (send, calls) = channel();
    std::thread::spawn(move || {
        for mut caller in listener.incoming().flatten() {
            let from = caller.peer_addr().unwrap();
            let mut said = [0; 4];
            if caller.read_exact(&mut said).is_ok() && &said == b"ping" {
                let _ = caller.write_all(b"pong");
                let _ = send.send(from);
            }
        }
    });
    (address, calls)
}

fn refused(seen: &Snapshot) {
    let why = String::from_utf8_lossy(&seen.stderr);
    assert_eq!(seen.exit, Some(Exit::Code(9)), "{why}");
    assert_eq!(why, "PermissionDenied");
}

#[test]
fn a_call_reaches_the_granted_address_only() {
    let (address, calls) = peer();
    let args = ["call", &address.to_string()];
    let port = address.port();
    let seen = run(args, tcp(&address.to_string()));
    assert_eq!(
        (&seen.stdout[..], seen.exit),
        (&b"pong"[..], Some(Exit::Code(0)))
    );
    assert!(calls.recv_timeout(Duration::from_secs(5)).is_ok());

    let requests = Network {
        requests: vec![format!("http://{address}").parse().unwrap()],
        ..Network::default()
    };
    let answers = Network {
        tcp: Sockets {
            remote: Vec::new(),
            local: vec!["*:*".parse().unwrap()],
        },
        ..Network::default()
    };
    for network in [
        Network::default(),
        tcp(&format!("127.0.0.2:{port}")),
        tcp("127.0.0.1:1"),
        udp("*:*"),
        requests,
        answers,
    ] {
        refused(&run(args, network));
    }
    assert!(calls.recv_timeout(Duration::from_millis(50)).is_err());
}

#[test]
fn a_name_is_looked_up_and_reached_when_a_grant_names_it() {
    let (address, calls) = peer();
    let port = address.port();
    let name = format!("localhost:{port}");
    let seen = run(["call", &name], tcp(&name));
    let why = String::from_utf8_lossy(&seen.stderr);
    assert_eq!(
        (&seen.stdout[..], seen.exit),
        (&b"pong"[..], Some(Exit::Code(0))),
        "{why}"
    );
    assert!(calls.recv_timeout(Duration::from_secs(5)).is_ok());

    for reach in [format!("127.0.0.1:{port}"), format!("example.com:{port}")] {
        let seen = run(["call", &name], tcp(&reach));
        assert_eq!(seen.exit, Some(Exit::Code(9)), "{reach}");
    }
    let seen = run(["call", &name], tcp("localhost:1"));
    refused(&seen);
    refused(&run(["call", &address.to_string()], tcp(&name)));
    assert!(calls.recv_timeout(Duration::from_millis(50)).is_err());
}

#[test]
fn answering_needs_a_local_address() {
    let local = Network {
        tcp: Sockets {
            remote: Vec::new(),
            local: vec!["127.0.0.1:*".parse().unwrap()],
        },
        ..Network::default()
    };
    let mut book = RunBook::default();
    let id = start(&mut book, ["answer", "127.0.0.1:0"], local.clone());
    let view = book.attach(id, |_| true).unwrap();
    let started = Instant::now();
    let address: SocketAddr = loop {
        let seen = book.read(view).unwrap();
        if let Some(line) = seen.stdout.strip_suffix(b"\n") {
            break std::str::from_utf8(line).unwrap().parse().unwrap();
        }
        assert!(
            started.elapsed() < Duration::from_secs(20) && seen.exit.is_none(),
            "{seen:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    };
    let mut said = String::new();
    TcpStream::connect(address)
        .unwrap()
        .read_to_string(&mut said)
        .unwrap();
    assert_eq!(said, "pong");
    assert_eq!(book.wait(id).unwrap().exit, Some(Exit::Code(0)));

    refused(&run(["answer", "0.0.0.0:0"], local));
    refused(&run(["answer", "127.0.0.1:0"], tcp("*:*")));
}

#[test]
fn a_datagram_needs_its_own_grant() {
    let peer = UdpSocket::bind("127.0.0.1:0").unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let address = peer.local_addr().unwrap().to_string();
    let answering = std::thread::spawn(move || {
        let mut said = [0; 8];
        let (len, from) = peer.recv_from(&mut said).unwrap();
        peer.send_to(b"pong", from).unwrap();
        peer.set_read_timeout(Some(Duration::from_millis(50)))
            .unwrap();
        (said[..len].to_vec(), peer)
    });
    let seen = run(["datagram", &address], udp(&address));
    assert_eq!(
        (&seen.stdout[..], seen.exit),
        (&b"pong"[..], Some(Exit::Code(0)))
    );
    let (said, peer) = answering.join().unwrap();
    assert_eq!(said, b"ping");
    refused(&run(["datagram", &address], tcp("*:*")));
    refused(&run(["datagram", &address], udp("127.0.0.1:1")));
    assert!(peer.recv_from(&mut [0; 8]).is_err());
}

#[test]
fn stopping_a_run_closes_a_call_that_waits() {
    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = silent.local_addr().unwrap().to_string();
    let mut book = RunBook::default();
    let id = start(&mut book, ["call", &address], tcp(&address));
    let (mut caller, _) = silent.accept().unwrap();
    caller
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    caller.read_exact(&mut [0; 4]).unwrap();
    assert_eq!(book.status(id), Some(None));
    let (other, _calls) = peer();
    let other = start(&mut book, ["call", &other.to_string()], tcp("127.0.0.1:*"));
    assert!(book.stop(id));
    assert_eq!(book.wait(id).unwrap().exit, Some(Exit::Cancelled));
    assert_eq!(caller.read(&mut [0; 4]).unwrap_or(0), 0);
    assert_eq!(book.wait(other).unwrap().stdout, b"pong");
}
