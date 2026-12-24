//! Command-line entry to the Graphshell WASI host. The only inputs are those
//! explicitly supplied by the caller. In particular, stdin is closed by default.
use std::error::Error;
use std::io::Write;
use std::iter::Peekable;
use std::time::Duration;
use std::{env, fs, io};

use wasi_host::http::{HeaderMap, HeaderName, HeaderValue, Request};
use wasi_host::{
    Artifact, Binding, Budget, Command, End, Exit, Hash, MAX_COMPONENT_BYTES, RunBook, Service,
    options::{self, bounded, inputs},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const HELP: &str = "graphshell-wasi inspect FILE [--wit]
graphshell-wasi bind FILE [inputs] [-- arguments...]
graphshell-wasi run [--timeout-ms N] FILE [inputs] [-- arguments...]
graphshell-wasi launch [--timeout-ms N] BINDING FILE [inputs] [-- arguments...]
graphshell-wasi request [--timeout-ms N] [--header NAME=VALUE] METHOD URL FILE [inputs]

Inspect and bind never run guest code. Bind prints a comparison key, not a grant.
Launch requires the same inputs and fresh grants. Run explicitly starts a new command.
Request hands one HTTP request to a service in FILE, with --stdin as its body. The
answer's body goes to standard output, and everything else to standard error. URL is
what the service sees: nothing is looked up or connected to.

Inputs:";

fn main() {
    let code = match execute() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("graphshell-wasi: {error:#}");
            1
        },
    };
    std::process::exit(code);
}

fn execute() -> Result<i32> {
    let mut args = env::args().skip(1).peekable();
    let mode = args.next().unwrap_or_default();
    let mut budget = Budget::interactive();
    match mode.as_str() {
        "inspect" => inspect(args),
        "bind" | "run" | "launch" => {
            while mode != "bind" && args.next_if_eq("--timeout-ms").is_some() {
                options::timeout(args.next().as_deref(), &mut budget)?;
            }
            command(&mode, args, budget)
        },
        "request" => request(args, budget),
        "-h" | "--help" | "" => {
            println!("{HELP}\n{}", options::HELP);
            Ok(0)
        },
        _ => Err(format!("{HELP}\n{}", options::HELP).into()),
    }
}

fn open(file: Option<String>) -> Result<(String, Artifact)> {
    let file = file.ok_or(HELP)?;
    let artifact = Artifact::inspect(&bounded(fs::File::open(&file)?, MAX_COMPONENT_BYTES)?)?;
    let id = artifact.identity();
    if let Some(adapter) = &id.adapter {
        eprintln!(
            "Preview 1 adapter {} (WASI {}): {}\noriginal: {}\ncomponent: {}",
            adapter.name,
            adapter.version,
            adapter.digest.to_oci(),
            id.original.to_oci(),
            id.component.to_oci()
        );
    }
    Ok((file, artifact))
}

fn inspect(mut args: impl Iterator<Item = String>) -> Result<i32> {
    let (_, artifact) = open(args.next())?;
    let wit = match args.next().as_deref() {
        None => false,
        Some("--wit") if args.next().is_none() => true,
        _ => return Err(HELP.into()),
    };
    println!(
        "component: {}\ncandidate: {:?}",
        artifact.identity().component.to_oci(),
        artifact.role()
    );
    if artifact.roles().len() > 1 {
        println!("entries: {:?}", artifact.roles());
    }
    for name in artifact.imports() {
        println!("import: {name:?}");
    }
    for name in artifact.exports() {
        println!("export: {name:?}");
    }
    if wit {
        println!("{}", artifact.wit()?);
    }
    let command = Command::prepare(&artifact.clone().as_command());
    let service = Service::prepare(&artifact.as_service());
    for (kind, checked) in [("command", command.err()), ("service", service.err())] {
        match checked {
            None => println!("{kind}: compatible"),
            Some(e) => println!("{kind}: unavailable ({e:#})"),
        }
    }
    Ok(0)
}

fn command(mode: &str, mut args: impl Iterator<Item = String>, budget: Budget) -> Result<i32> {
    let pin = if mode == "launch" {
        let key = args.next().ok_or("binding required")?;
        Some(Binding(Hash::parse(&key)?))
    } else {
        None
    };
    let (file, artifact) = open(args.next())?;
    let input = inputs(&file, args, budget.transfer_bytes, false)?;
    let command = Command::prepare(&artifact.as_command())
        .map_err(|e| format!("cannot prepare command: {e:#}"))?;
    let binding = pin.unwrap_or_else(|| Binding::for_inputs(command.identity(), &input));
    if mode == "bind" {
        println!("{}", binding.0.to_oci());
        return Ok(0);
    }
    let mut runs = RunBook::default();
    // These are the caller's fresh, explicit command-line grants, not values
    // loaded from a saved binding or supplied by the component.
    let run = runs
        .launch(command, binding, input, budget, |_, _| true)
        .map_err(|e| format!("cannot launch: {e:#}"))?;
    let output = runs.wait(run).ok_or("run disappeared")?;
    io::stdout().lock().write_all(&output.stdout)?;
    io::stderr().lock().write_all(&output.stderr)?;
    if output.at_capacity {
        eprintln!("graphshell-wasi: output reached the capture limit");
    }
    match output.exit {
        Some(Exit::Code(code)) => Ok(code),
        Some(Exit::Failed(why)) => Err(why.into()),
        Some(Exit::Cancelled) => Err("cancelled".into()),
        None => Err("worker has no exit status".into()),
    }
}

fn print_fields(fields: &HeaderMap) {
    for (name, value) in fields {
        eprintln!("{name}: {}", String::from_utf8_lossy(value.as_bytes()));
    }
}

fn request(mut args: Peekable<impl Iterator<Item = String>>, mut budget: Budget) -> Result<i32> {
    let mut asked = Request::builder();
    while let Some(flag) = args.next_if(|arg| arg.starts_with("--")) {
        match flag.as_str() {
            "--timeout-ms" => options::timeout(args.next().as_deref(), &mut budget)?,
            "--header" => {
                let pair = args.next().ok_or("missing NAME=VALUE")?;
                let (name, value) = pair.split_once('=').ok_or("expected NAME=VALUE")?;
                asked = asked.header(name.parse::<HeaderName>()?, value.parse::<HeaderValue>()?);
            },
            _ => return Err(HELP.into()),
        }
    }
    asked = asked.method(args.next().ok_or("method required")?.as_str());
    asked = asked.uri(args.next().ok_or("URL required")?);
    let (file, artifact) = open(args.next())?;
    let mut input = inputs(&file, args, budget.transfer_bytes, false)?;
    let asked = asked.body(std::mem::take(&mut input.stdin).into())?;
    let service = Service::prepare(&artifact.as_service())
        .map_err(|e| format!("cannot prepare service: {e:#}"))?;
    let binding = Binding::for_inputs(service.identity(), &input);
    let mut runs = RunBook::default();
    let run = runs
        .serve(service, binding, input, budget, 1, |_, _| true)
        .map_err(|e| format!("cannot open the service: {e:#}"))?;
    let view = runs.attach(run, |_| true).ok_or("run disappeared")?;
    let id = runs
        .ask(run, asked)
        .map_err(|e| format!("cannot send the request: {e:#}"))?;
    let (mut written, mut told) = (0, false);
    let answer = loop {
        let answer = runs.answer(id, written).ok_or("the request disappeared")?;
        if !told && let Some(status) = answer.status {
            told = true;
            eprintln!("{status}");
            print_fields(&answer.headers);
        }
        io::stdout().lock().write_all(&answer.body)?;
        written += answer.body.len();
        if answer.handler.is_some() {
            break answer;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    io::stdout().flush()?;
    print_fields(&answer.trailers);
    let said = runs.read(view).ok_or("run disappeared")?;
    io::stderr()
        .lock()
        .write_all(&[said.stdout, said.stderr].concat())?;
    match (answer.end, answer.handler) {
        (Some(End::Complete), Some(End::Complete)) => Ok(0),
        (Some(End::Failed(why)), _) => Err(format!("the answer failed: {why}").into()),
        (_, Some(End::Failed(why))) => Err(format!("failed after its answer: {why}").into()),
        _ => Err("cancelled".into()),
    }
}
