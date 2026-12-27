use std::time::{Duration, Instant};

use guest_sandbox::WATCHDOG_TICK;
use guest_sandbox::wasmtime::Error;
use wasi_host::{
    Artifact, Binding, Budget, Command, Directory, End, Exit, Inputs, Malformed, Network,
    REQUESTS_AT_ONCE, RunBook, RunId, Service, Sockets, ViewId, http,
};

use super::case::{Request, Stream, World};
use super::{Answer, Host, Launch, PATIENCE, Refusal};
use crate::Result;

const RUN_LIMIT: Duration = Duration::from_secs(10);

struct Embedded {
    book: RunBook,
    run: RunId,
    view: ViewId,
    taken: [usize; 2],
    killed: bool,
}

pub fn start(launch: &Launch) -> std::result::Result<Box<dyn Host>, Refusal> {
    let unsupported = |error: Error| Refusal::Unsupported(format!("{error:#}"));
    let broken = |error: Error| Refusal::Broken(format!("{error:#}"));
    let artifact: &Artifact = launch
        .artifact
        .expect("the embedded host is given what it inspected");
    let name = launch
        .file
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let inputs = Inputs {
        args: std::iter::once(name.into_owned())
            .chain(launch.args.iter().cloned())
            .collect(),
        environment: launch.environment.clone(),
        live_stdin: launch.world == World::Command,
        directories: launch
            .root
            .iter()
            .map(|root| Directory {
                host: root.clone(),
                guest: "/".into(),
                writable: true,
            })
            .collect(),
        network: network(launch).map_err(|error| Refusal::Broken(error.to_string()))?,
        ..Inputs::default()
    };
    let budget = Budget {
        epoch_deadline_ticks: u64::try_from(RUN_LIMIT.as_nanos() / WATCHDOG_TICK.as_nanos())
            .expect("the limit is a small number of ticks"),
        ..Budget::interactive()
    };
    let mut book = RunBook::default();
    let started = if launch.world == World::Command {
        let command = Command::prepare(artifact).map_err(unsupported)?;
        let binding = Binding::for_inputs(command.identity(), &inputs);
        book.launch(command, binding, inputs, budget, |_, _| true)
    } else {
        let service = Service::prepare(artifact).map_err(unsupported)?;
        let binding = Binding::for_inputs(service.identity(), &inputs);
        book.serve(
            service,
            binding,
            inputs,
            budget,
            REQUESTS_AT_ONCE,
            |_, _| true,
        )
    };
    let run = started.map_err(broken)?;
    let view = book
        .attach(run, |_| true)
        .ok_or_else(|| Refusal::Broken("the run is gone".into()))?;
    Ok(Box::new(Embedded {
        book,
        run,
        view,
        taken: [0; 2],
        killed: false,
    }))
}

fn network(launch: &Launch) -> std::result::Result<Network, Malformed> {
    let sockets = if launch.sockets {
        Sockets {
            remote: vec!["*:*".parse()?],
            local: vec!["*:*".parse()?],
        }
    } else {
        Sockets::default()
    };
    Ok(Network {
        tcp: sockets.clone(),
        udp: sockets,
        requests: launch
            .origins()
            .map(|origin| origin.parse())
            .collect::<std::result::Result<_, _>>()?,
    })
}

impl Embedded {
    fn until(&mut self, from: Stream, enough: impl Fn(&[u8]) -> Option<usize>) -> Vec<u8> {
        let started = Instant::now();
        loop {
            let Some(seen) = self.book.read(self.view) else {
                return Vec::new();
            };
            let (bytes, taken) = match from {
                Stream::Stdout => (&seen.stdout, &mut self.taken[0]),
                Stream::Stderr => (&seen.stderr, &mut self.taken[1]),
            };
            let rest = &bytes[*taken..];
            let len = match enough(rest) {
                Some(len) => len,
                None if seen.exit.is_some() || started.elapsed() > PATIENCE => rest.len(),
                None => {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                },
            };
            let found = rest[..len].to_vec();
            *taken += len;
            return found;
        }
    }
}

impl Host for Embedded {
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
        if !self.book.focus_input(self.view) {
            return Err("the run takes no input".into());
        }
        let started = Instant::now();
        let mut rest = bytes;
        while !rest.is_empty() {
            match self.book.write(self.view, rest) {
                Ok(sent) => rest = &rest[sent..],
                Err(error)
                    if error.kind() == std::io::ErrorKind::WouldBlock
                        && started.elapsed() < PATIENCE =>
                {
                    std::thread::sleep(Duration::from_millis(5));
                },
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }

    fn request(&mut self, request: &Request) -> Result<Answer> {
        let mut asked = http::Request::builder()
            .method(request.method.as_str())
            .uri(format!("http://service.test{}", request.path));
        for (name, value) in &request.headers {
            asked = asked.header(name, value);
        }
        let asked = asked.body(request.body.clone().into_bytes().into())?;
        let id = self.book.ask(self.run, asked)?;
        let started = Instant::now();
        loop {
            let answer = self.book.answer(id, 0).ok_or("the request is gone")?;
            let late = started.elapsed() > PATIENCE;
            match (answer.end, answer.handler) {
                (Some(End::Complete), Some(End::Complete)) => {},
                (Some(End::Complete), None) if late => {},
                (_, Some(End::Failed(why))) => return Err(why.into()),
                (_, Some(End::Cancelled)) => return Err("cancelled".into()),
                (_, _) if late => return Err("no answer at the time limit".into()),
                (_, _) => {
                    std::thread::sleep(Duration::from_millis(5));
                    continue;
                },
            }
            let headers = answer.headers.iter().map(|(name, value)| {
                (
                    name.to_string(),
                    String::from_utf8_lossy(value.as_bytes()).into_owned(),
                )
            });
            return Ok(Answer {
                status: answer.status.ok_or("no status")?.as_u16(),
                headers: headers.collect(),
                body: answer.body,
            });
        }
    }

    fn kill(&mut self) -> Result<()> {
        self.killed = self.book.stop(self.run);
        if self.killed {
            Ok(())
        } else {
            Err("the run had already ended".into())
        }
    }

    fn finish(&mut self) -> std::result::Result<i32, String> {
        if self.book.focus_input(self.view) {
            self.book.end_input(self.view);
        }
        match self.book.wait(self.run).and_then(|seen| seen.exit) {
            Some(Exit::Code(code)) => Ok(code),
            Some(Exit::Cancelled) if self.killed => Ok(0),
            Some(Exit::Cancelled) => Err("cancelled".into()),
            Some(Exit::Failed(why)) => Err(why),
            None => Err("no exit".into()),
        }
    }

    fn output(&mut self) -> String {
        let Some(seen) = self.book.read(self.view) else {
            return String::new();
        };
        super::quoted(&seen.stdout, &seen.stderr)
    }
}
