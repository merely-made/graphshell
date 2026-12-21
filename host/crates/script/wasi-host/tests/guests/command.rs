// Compile this same ordinary Rust command with each WASI target.
use std::io::{Read, Write};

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
        _ => {
            assert!(std::env::vars_os().next().is_none());
            print!("no environment");
        },
    }
}
