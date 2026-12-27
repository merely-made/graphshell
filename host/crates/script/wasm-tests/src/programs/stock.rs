use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::case::{Request, Stream, World};
use super::wire::{self, Message};
use super::{Answer, Host, Launch, PATIENCE, Refusal};
use crate::Result;

struct Stock {
    child: Child,
    streams: [Kept; 2],
    taken: [usize; 2],
    server: Option<String>,
}

#[derive(Clone, Default)]
struct Kept(Arc<Mutex<(Vec<u8>, bool)>>);

impl Kept {
    fn follow(&self, mut from: impl Read + Send + 'static) {
        let kept = self.clone();
        std::thread::spawn(move || {
            let mut buffer = [0; 4096];
            loop {
                let read = from.read(&mut buffer).unwrap_or(0);
                let mut held = kept.0.lock().unwrap_or_else(PoisonError::into_inner);
                held.0.extend_from_slice(&buffer[..read]);
                if read == 0 {
                    held.1 = true;
                    return;
                }
            }
        });
    }
}

pub fn start(program: &Path, launch: &Launch) -> std::result::Result<Box<dyn Host>, Refusal> {
    let broken = |error: &dyn std::fmt::Display| Refusal::Broken(error.to_string());
    let mut command = Command::new(program);
    if launch.world == World::Service {
        command.args(["serve", "-Scli", "--addr=127.0.0.1:0"]);
    } else {
        command.arg("run");
    }
    command.arg("-Wcomponent-model-async");
    let mut offers = String::from("-Sp3");
    if launch.http {
        offers.push_str(",http");
    }
    if launch.sockets {
        offers.push_str(",inherit-network");
    }
    command.arg(offers);
    for (name, value) in &launch.environment {
        command.arg("--env").arg(format!("{name}={value}"));
    }
    if let Some(root) = &launch.root {
        command.arg("--dir").arg(format!("{}::/", root.display()));
    }
    let mut child = command
        .arg(launch.file)
        .args(&launch.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| broken(&error))?;
    let streams = [Kept::default(), Kept::default()];
    streams[0].follow(child.stdout.take().ok_or_else(|| broken(&"no stdout"))?);
    streams[1].follow(child.stderr.take().ok_or_else(|| broken(&"no stderr"))?);
    Ok(Box::new(Stock {
        child,
        streams,
        taken: [0; 2],
        server: None,
    }))
}

impl Stock {
    fn until(&mut self, from: Stream, enough: impl Fn(&[u8]) -> Option<usize>) -> Vec<u8> {
        let which = usize::from(from == Stream::Stderr);
        let started = Instant::now();
        loop {
            {
                let held = self.streams[which]
                    .0
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                let rest = &held.0[self.taken[which]..];
                let len = enough(rest)
                    .or_else(|| (held.1 || started.elapsed() > PATIENCE).then_some(rest.len()));
                if let Some(len) = len {
                    self.taken[which] += len;
                    return rest[..len].to_vec();
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn server(&mut self) -> Result<String> {
        if let Some(server) = &self.server {
            return Ok(server.clone());
        }
        let line = self.line(Stream::Stderr);
        let server = line
            .split_once("http://")
            .and_then(|(_, rest)| rest.split([' ', '/']).next())
            .ok_or_else(|| format!("expected a server address, got {line:?}"))?
            .to_owned();
        self.server = Some(server.clone());
        Ok(server)
    }
}

impl Host for Stock {
    fn read(&mut self, from: Stream, len: usize) -> Vec<u8> {
        self.until(from, |bytes| (bytes.len() >= len).then_some(len))
    }

    fn line(&mut self, from: Stream) -> String {
        let line = self.until(from, |bytes| {
            bytes.iter().position(|b| *b == b'\n').map(|at| at + 1)
        });
        String::from_utf8_lossy(&line).trim().to_owned()
    }

    fn write(&mut self, bytes: &[u8]) -> Result<()> {
        let stdin = self.child.stdin.as_mut().ok_or("the run takes no input")?;
        stdin.write_all(bytes)?;
        stdin.flush()?;
        Ok(())
    }

    fn request(&mut self, request: &Request) -> Result<Answer> {
        let server = self.server()?;
        let mut stream = TcpStream::connect(&server)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        let mut headers: wire::Fields = request.headers.clone().into_iter().collect();
        headers.push(("Host".into(), server));
        headers.push(("Connection".into(), "close".into()));
        if !request.body.is_empty() {
            headers.push(("Content-Length".into(), request.body.len().to_string()));
        }
        let start = format!("{} {} HTTP/1.1", request.method, request.path);
        wire::write(&mut stream, &start, &headers, request.body.as_bytes())?;
        let answer = Message::read(&stream, true, request.method != "HEAD")?;
        Ok(Answer {
            status: answer.start.split(' ').nth(1).ok_or("no status")?.parse()?,
            headers: answer.headers,
            body: answer.body,
        })
    }

    fn kill(&mut self) -> Result<()> {
        let status = Command::new("kill")
            .arg("-INT")
            .arg(self.child.id().to_string())
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err("the run had already ended".into())
        }
    }

    fn finish(&mut self) -> std::result::Result<i32, String> {
        drop(self.child.stdin.take());
        let started = Instant::now();
        while started.elapsed() < PATIENCE {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    return status.code().ok_or_else(|| status.to_string());
                },
                Ok(None) => std::thread::sleep(Duration::from_millis(5)),
                Err(error) => return Err(error.to_string()),
            }
        }
        Err("still running at the time limit".into())
    }

    fn output(&mut self) -> String {
        let [out, err] = &self.streams;
        let out = out.0.lock().unwrap_or_else(PoisonError::into_inner);
        let err = err.0.lock().unwrap_or_else(PoisonError::into_inner);
        super::quoted(&out.0, &err.0)
    }
}

impl Drop for Stock {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
