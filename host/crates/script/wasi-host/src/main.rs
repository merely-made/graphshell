//! Command-line entry to the Graphshell WASI host. The only inputs are those
//! explicitly supplied by the caller. In particular, stdin is closed by default.
use std::error::Error;
use std::io::{Read, Write};
use std::path::Path;
use std::{env, fs, io};

use wasi_host::{
    Artifact, Binding, Budget, Command, Directory, Exit, Inputs, MAX_COMPONENT_BYTES, RunBook,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const HELP: &str = "graphshell-wasi inspect FILE [--wit]
graphshell-wasi bind FILE [options] [-- arguments...]
graphshell-wasi run FILE [options] [-- arguments...]
graphshell-wasi launch BINDING FILE [options] [-- arguments...]

  --stdin FILE       read bytes from FILE (- for standard input)
  --env KEY=VALUE    provide one environment variable
  --ro NAME=DIR      grant a read-only directory at NAME
  --rw NAME=DIR      grant a writable directory at NAME

Inspect and bind never run guest code. Bind prints a comparison key, not a grant.
Launch requires the same inputs and fresh grants. Run explicitly starts a new command.";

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

fn bounded(reader: impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(format!("input exceeds {limit} bytes").into());
    }
    Ok(bytes)
}

fn inputs(file: &str, mut args: impl Iterator<Item = String>, limit: usize) -> Result<Inputs> {
    let name = Path::new(file)
        .file_name()
        .and_then(|os| os.to_str())
        .ok_or("missing file name")?;
    let mut input = Inputs {
        args: vec![name.to_owned()],
        ..Inputs::default()
    };
    let mut supplied = false;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--" => {
                input.args.extend(args);
                break;
            },
            "--stdin" if !supplied => {
                let source = args.next().ok_or("missing stdin file")?;
                input.stdin = if source == "-" {
                    bounded(io::stdin().lock(), limit)?
                } else {
                    bounded(fs::File::open(source)?, limit)?
                };
                supplied = true;
            },
            "--env" | "--ro" | "--rw" => {
                let pair = args.next().ok_or("missing NAME=VALUE")?;
                let (key, value) = pair
                    .split_once('=')
                    .filter(|(key, _)| !key.is_empty())
                    .ok_or("expected NAME=VALUE")?;
                if flag == "--env" {
                    input.environment.push((key.to_owned(), value.to_owned()));
                } else {
                    input.directories.push(Directory {
                        guest: key.to_owned(),
                        host: fs::canonicalize(value)?,
                        writable: flag == "--rw",
                    });
                }
            },
            _ => {
                return Err(
                    format!("unexpected option {flag:?}; use -- before guest arguments").into(),
                );
            },
        }
    }
    Ok(input)
}

fn execute() -> Result<i32> {
    let mut args = env::args().skip(1);
    let mode = args.next().unwrap_or_default();
    if matches!(mode.as_str(), "-h" | "--help" | "") {
        println!("{HELP}");
        return Ok(0);
    }
    if !matches!(mode.as_str(), "inspect" | "bind" | "run" | "launch") {
        return Err(HELP.into());
    }
    let pin = if mode == "launch" {
        Some(Binding(blake3::Hash::from_hex(
            args.next().ok_or("binding required")?,
        )?))
    } else {
        None
    };
    let file = args.next().ok_or(HELP)?;
    let artifact = Artifact::inspect(&bounded(fs::File::open(&file)?, MAX_COMPONENT_BYTES)?)?;
    let id = artifact.identity();
    if let Some(adapter) = &id.adapter {
        eprintln!(
            "Preview 1 adapter {} (WASI {}): {}\noriginal: {}\ncomponent: {}",
            adapter.name, adapter.version, adapter.digest, id.original, id.component
        );
    }
    if mode == "inspect" {
        let wit = match args.next().as_deref() {
            None => false,
            Some("--wit") if args.next().is_none() => true,
            _ => return Err(HELP.into()),
        };
        println!(
            "component: {}\ncandidate: {:?}",
            id.component,
            artifact.role()
        );
        for name in artifact.imports() {
            println!("import: {name:?}");
        }
        for name in artifact.exports() {
            println!("export: {name:?}");
        }
        if wit {
            println!("{}", artifact.wit()?);
        }
        match Command::prepare(&artifact) {
            Ok(_) => println!("command: compatible"),
            Err(e) => println!("command: unavailable ({e:#})"),
        }
        return Ok(0);
    }
    let budget = Budget::interactive();
    let input = inputs(&file, args, budget.transfer_bytes)?;
    let command =
        Command::prepare(&artifact).map_err(|e| format!("cannot prepare command: {e:#}"))?;
    let binding = pin.unwrap_or_else(|| Binding::for_inputs(id, &input));
    if mode == "bind" {
        println!("{}", binding.0);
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
