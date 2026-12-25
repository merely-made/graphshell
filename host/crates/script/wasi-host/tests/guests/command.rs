// Compile this same ordinary Rust command with each WASI target.
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("echo") => {
            let mut input = Vec::new();
            std::io::stdin().read_to_end(&mut input).unwrap();
            std::io::stdout().write_all(&input).unwrap();
            eprint!("{}", std::env::var("LABEL").unwrap_or_default());
        },
        Some("write") => {
            let opened = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open("/output/count");
            match opened.and_then(|mut f| f.write_all(b"x")) {
                Ok(()) => (),
                Err(_) => std::process::exit(7),
            }
        },
        Some("wait") => {
            std::io::stdout().write_all(b"waiting").unwrap();
            std::io::stdout().flush().unwrap();
            std::thread::sleep(std::time::Duration::from_secs(90));
        },
        Some("burn") => {
            std::io::stdout().write_all(b"busy").unwrap();
            std::io::stdout().flush().unwrap();
            loop {
                std::hint::spin_loop();
            }
        },
        Some("exit") => std::process::exit(17),
        Some("call") => call(&std::env::args().nth(2).unwrap()),
        Some("answer") => answer(&std::env::args().nth(2).unwrap()),
        Some("datagram") => datagram(&std::env::args().nth(2).unwrap()),
        _ => {
            assert!(std::env::vars_os().next().is_none());
            print!("no environment");
        },
    }
}

fn or_exit<T>(result: std::io::Result<T>) -> T {
    result.unwrap_or_else(|error| {
        eprint!("{:?}", error.kind());
        std::process::exit(9)
    })
}

fn call(to: &str) {
    let mut stream = or_exit(TcpStream::connect(to));
    stream.write_all(b"ping").unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    print!("{answer}");
}

fn answer(at: &str) {
    let listener = or_exit(TcpListener::bind(at));
    println!("{}", listener.local_addr().unwrap());
    let (mut stream, _) = or_exit(listener.accept());
    stream.write_all(b"pong").unwrap();
}

fn datagram(to: &str) {
    let socket = or_exit(UdpSocket::bind("0.0.0.0:0"));
    or_exit(socket.send_to(b"ping", to));
    let mut answer = [0; 4];
    let (len, _) = socket.recv_from(&mut answer).unwrap();
    std::io::stdout().write_all(&answer[..len]).unwrap();
}
