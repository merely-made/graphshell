mod case;
mod embedded;
mod servers;
mod stock;
mod wire;

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use case::{Case, Operation, Proposal, Request, Stream, World};
use wasi_host::{Artifact, Hash, Role};

use crate::Result;
use crate::report::{Observed, Outcome};

const PATIENCE: Duration = Duration::from_secs(5);
const SERVER: &str = "HTTP_SERVER_";

pub enum On {
    Graphshell,
    Stock(PathBuf),
}

struct Launch<'a> {
    file: &'a Path,
    artifact: Option<&'a Artifact>,
    args: Vec<String>,
    environment: Vec<(String, String)>,
    root: Option<PathBuf>,
    world: World,
    sockets: bool,
    http: bool,
}

struct Answer {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

enum Refusal {
    Unsupported(String),
    Broken(String),
}

trait Host {
    fn read(&mut self, from: Stream, len: usize) -> Vec<u8>;
    fn line(&mut self, from: Stream) -> String;
    fn write(&mut self, bytes: &[u8]) -> Result<()>;
    fn request(&mut self, request: &Request) -> Result<Answer>;
    fn kill(&mut self) -> Result<()>;
    fn finish(&mut self) -> std::result::Result<i32, String>;
    fn output(&mut self) -> String;
}

struct Session {
    host: Option<Box<dyn Host>>,
    sockets: BTreeMap<String, TcpStream>,
}

pub fn run(path: &Path, on: &On, scratch: &Path) -> Result<Observed> {
    let case = Case::beside(path)?;
    let bytes = fs::read(path)?;
    let mut seen = Observed::new(Outcome::Passed);
    let artifact = match on {
        On::Graphshell => match Artifact::inspect(&bytes) {
            Ok(artifact) => Some(match case.world {
                World::Command => artifact.as_command(),
                World::Service => artifact.as_service(),
            }),
            Err(error) => {
                seen.component = Some(Hash::sha256(&bytes).to_oci());
                seen.outcome = Outcome::Unsupported;
                seen.fail("inspect", error);
                return Ok(seen);
            },
        },
        On::Stock(_) => None,
    };
    if let Some(artifact) = &artifact {
        let id = artifact.identity();
        seen.component = Some(id.component.to_oci());
        seen.world = world(artifact.role()).map(str::to_owned);
        seen.adapter = id.adapter.as_ref().map(|adapter| {
            format!(
                "{} (WASI {}) {}",
                adapter.name,
                adapter.version,
                adapter.digest.to_oci()
            )
        });
    }
    let mut session = Session {
        host: None,
        sockets: BTreeMap::new(),
    };
    let mut roots = Vec::new();
    for operation in &case.operations {
        let at = format!("{} {}", seen.checks + 1, operation.name());
        seen.checks += 1;
        if let Operation::Run(run) = operation {
            let mut launch = Launch {
                file: path,
                artifact: artifact.as_ref(),
                args: run.args.clone(),
                environment: run.env.clone().into_iter().collect(),
                root: None,
                world: case.world,
                sockets: case.proposals.contains(&Proposal::Sockets),
                http: case.proposals.contains(&Proposal::Http),
            };
            for server in &case.servers {
                let address = servers::start(server)?;
                let name = format!("{SERVER}{}", server.name.to_ascii_uppercase());
                launch.environment.push((name, address.to_string()));
            }
            if let Some(root) = &run.root {
                let source = path.with_file_name(root);
                let copy = scratch.join(root);
                copy_tree(&source, &copy)?;
                tidy(&copy)?;
                roots.push((source, copy.clone()));
                launch.root = Some(copy);
            }
            seen.grants = launch.grants();
            let started = match on {
                On::Graphshell => embedded::start(&launch),
                On::Stock(program) => stock::start(program, &launch),
            };
            match started {
                Ok(host) => session.host = Some(host),
                Err(Refusal::Unsupported(why)) => {
                    seen.outcome = Outcome::Unsupported;
                    seen.fail(at, why);
                    return Ok(seen);
                },
                Err(Refusal::Broken(why)) => {
                    seen.outcome = Outcome::Failed;
                    seen.fail(at, why);
                    return Ok(seen);
                },
            }
        } else if let Err(error) = session.step(operation) {
            seen.outcome = Outcome::Failed;
            seen.fail(at, error);
            return Ok(seen);
        }
    }
    drop(session);
    for (source, copy) in roots {
        seen.checks += 1;
        tidy(&copy)?;
        if let Some(why) = left_behind(&source, &copy)? {
            seen.outcome = Outcome::Failed;
            seen.fail("cleanup", why);
        }
    }
    Ok(seen)
}

fn world(role: Role) -> Option<&'static str> {
    Some(match role {
        Role::Command02 => "wasi:cli/command@0.2",
        Role::Command03 => "wasi:cli/command@0.3",
        Role::Service02 => "wasi:http/proxy@0.2",
        Role::Service03 => "wasi:http/service@0.3",
        Role::Middleware03 => "wasi:http/middleware@0.3",
        Role::Other => return None,
    })
}

impl Launch<'_> {
    fn origins(&self) -> impl Iterator<Item = String> {
        self.environment
            .iter()
            .filter(|(name, _)| self.http && name.starts_with(SERVER))
            .map(|(_, address)| format!("http://{address}"))
    }

    fn grants(&self) -> Vec<String> {
        let mut grants: Vec<_> = self
            .environment
            .iter()
            .map(|(name, _)| format!("environment {name}"))
            .collect();
        if self.root.is_some() {
            grants.push("directory / for writing".into());
        }
        if self.sockets {
            grants.push("any TCP and UDP address, both ways".into());
        }
        grants.extend(
            self.origins()
                .map(|origin| format!("HTTP requests to {origin}")),
        );
        grants
    }
}

impl Operation {
    fn name(&self) -> &'static str {
        match self {
            Self::Run(_) => "run",
            Self::Wait { .. } => "wait",
            Self::Read {
                id: Stream::Stdout, ..
            } => "read stdout",
            Self::Read {
                id: Stream::Stderr, ..
            } => "read stderr",
            Self::Write { .. } => "write",
            Self::Connect { .. } => "connect",
            Self::Send { .. } => "send",
            Self::Recv { .. } => "receive",
            Self::Request(_) => "request",
            Self::Kill { .. } => "kill",
        }
    }
}

impl Session {
    fn step(&mut self, operation: &Operation) -> Result<()> {
        let host = self.host.as_mut().ok_or("nothing is running")?;
        match operation {
            Operation::Run(_) => return Err("a second run in one case".into()),
            Operation::Wait { exit_code } => {
                let ended = host.finish();
                if ended.as_ref() != Ok(exit_code) {
                    let ended = ended.map_or_else(|why| why, |code| format!("exit {code}"));
                    let output = host.output();
                    return Err(format!("expected exit {exit_code}{output}; got {ended}").into());
                }
                self.host = None;
            },
            Operation::Read { id, payload } => {
                let found = host.read(*id, payload.len());
                if found != payload.as_bytes() {
                    let found = String::from_utf8_lossy(&found).into_owned();
                    let output = host.output();
                    return Err(format!("expected {payload:?}, got {found:?}{output}").into());
                }
            },
            Operation::Write { id, payload } => {
                if id != "stdin" {
                    return Err(format!("no writable stream {id}").into());
                }
                host.write(payload.as_bytes())?;
            },
            Operation::Connect { id, protocol_type } => {
                if protocol_type != "tcp" {
                    return Err(format!("no way to connect over {protocol_type}").into());
                }
                let line = host.line(Stream::Stdout);
                let address: SocketAddr = line
                    .parse()
                    .map_err(|_| format!("expected an address, got {line:?}{}", host.output()))?;
                let socket = TcpStream::connect_timeout(&address, PATIENCE)?;
                socket.set_read_timeout(Some(PATIENCE))?;
                self.sockets.insert(id.clone(), socket);
            },
            Operation::Send { id, payload } => {
                let socket = self.sockets.get_mut(id).ok_or("no such socket")?;
                socket.write_all(payload.as_bytes())?;
            },
            Operation::Recv { id, payload } => {
                let socket = self.sockets.get_mut(id).ok_or("no such socket")?;
                let mut found = vec![0; payload.len()];
                socket.read_exact(&mut found)?;
                if found != payload.as_bytes() {
                    let found = String::from_utf8_lossy(&found);
                    return Err(format!("expected {payload:?}, got {found:?}").into());
                }
            },
            Operation::Request(request) => {
                let answer = host.request(request);
                let output = host.output();
                check(
                    request,
                    &answer.map_err(|error| format!("{error}{output}"))?,
                    &output,
                )?;
            },
            Operation::Kill { .. } => host.kill()?,
        }
        Ok(())
    }
}

fn quoted(stdout: &[u8], stderr: &[u8]) -> String {
    [("stdout", stdout), ("stderr", stderr)]
        .iter()
        .filter(|(_, bytes)| !bytes.is_empty())
        .map(|(name, bytes)| format!("; {name}: {}", String::from_utf8_lossy(bytes).trim()))
        .collect()
}

fn check(request: &Request, answer: &Answer, output: &str) -> Result<()> {
    let expected = &request.response;
    let body = String::from_utf8_lossy(&answer.body);
    if answer.status != expected.status {
        return Err(format!(
            "expected status {}, got {} with {body:?}{output}",
            expected.status, answer.status
        )
        .into());
    }
    for (name, value) in &expected.headers {
        let found: Vec<_> = answer
            .headers
            .iter()
            .filter(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
            .collect();
        if found.join(", ") != *value {
            return Err(format!("expected header {name}: {value}, got {found:?}").into());
        }
    }
    if body != expected.body {
        return Err(format!("expected body {:?}, got {body:?}", expected.body).into());
    }
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    let entries = fs::read_dir(from).map_err(|error| format!("{}: {error}", from.display()))?;
    for entry in entries {
        let entry = entry?;
        let copy = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &copy)?;
        } else {
            fs::copy(entry.path(), copy)?;
        }
    }
    Ok(())
}

fn is_scratch(path: &Path) -> bool {
    path.extension().is_some_and(|end| end == "cleanup")
}

fn tidy(dir: &Path) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        match (is_scratch(&entry.path()), kind.is_dir()) {
            (true, true) => fs::remove_dir_all(entry.path())?,
            (true, false) if !kind.is_symlink() => fs::remove_file(entry.path())?,
            (false, true) => tidy(&entry.path())?,
            _ => {},
        }
    }
    Ok(())
}

fn tree(dir: &Path, base: &Path, found: &mut BTreeMap<PathBuf, Option<Vec<u8>>>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let path = entry.path();
        let name = path.strip_prefix(base)?.to_owned();
        if is_scratch(&path) {
            continue;
        }
        if kind.is_dir() {
            found.insert(name, None);
            tree(&path, base, found)?;
        } else if kind.is_file() {
            found.insert(name, Some(fs::read(&path)?));
        } else {
            found.insert(name, None);
        }
    }
    Ok(())
}

fn left_behind(source: &Path, copy: &Path) -> Result<Option<String>> {
    let (mut before, mut after) = (BTreeMap::new(), BTreeMap::new());
    tree(source, source, &mut before)?;
    tree(copy, copy, &mut after)?;
    let changed: Vec<_> = before
        .iter()
        .filter(|(name, bytes)| after.get(*name) != Some(*bytes))
        .chain(after.iter().filter(|(name, _)| !before.contains_key(*name)))
        .map(|(name, _)| name.display().to_string())
        .collect();
    Ok(
        (!changed.is_empty())
            .then(|| format!("the run left these changed: {}", changed.join(", "))),
    )
}
