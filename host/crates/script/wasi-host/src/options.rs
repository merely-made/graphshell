//! Argument and grant parsing shared by native command entry points.
use crate::{Budget, Directory, Inputs, WATCHDOG_TICK};
use std::io::Read;
use std::{error::Error, fs, io, path::Path};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// What [`inputs`] reads, for the help text of each entry point.
pub const HELP: &str = "\
  --stdin FILE             read bytes from FILE (- for standard input)
  --env NAME=VALUE         provide one environment variable
  --ro NAME=DIR            grant a read-only directory at NAME
  --rw NAME=DIR            grant a writable directory at NAME
  --tcp HOST:PORT          let it call HOST:PORT
  --tcp-listen HOST:PORT   let it answer calls on this address of this machine
  --udp HOST:PORT          let it exchange packets with HOST:PORT
  --udp-listen HOST:PORT   let it receive packets from anyone on this address
  --http ORIGIN            let it send HTTP requests to ORIGIN (https://example.com)

HOST and PORT may each be * for any. A run reaches nothing that is not granted.";

/// Set how long a run may take, rounded up to sandbox ticks.
///
/// # Errors
/// Refuses text that is not a number of milliseconds in range.
pub fn timeout(milliseconds: Option<&str>, budget: &mut Budget) -> Result<()> {
    let ms: u64 = milliseconds.ok_or("missing milliseconds")?.parse()?;
    let ticks = u128::from(ms).div_ceil(WATCHDOG_TICK.as_millis());
    if ticks == 0 || ticks > u128::from(u32::MAX) {
        return Err("duration outside supported range".into());
    }
    budget.epoch_deadline_ticks = u64::try_from(ticks)?;
    Ok(())
}

/// Read at most one byte beyond the allowed input.
///
/// # Errors
/// Refuses unreadable or oversized input.
pub fn bounded(reader: impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take((limit as u64).saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(format!("input exceeds {limit} bytes").into());
    }
    Ok(bytes)
}

/// Parse explicit local grants and preserve the guest argument list verbatim.
///
/// # Errors
/// Reports malformed options, unreadable inputs and oversized stdin.
pub fn inputs(
    file: &str,
    mut args: impl Iterator<Item = String>,
    limit: usize,
    live_stdin: bool,
) -> Result<Inputs> {
    let name = Path::new(file)
        .file_name()
        .and_then(|os| os.to_str())
        .ok_or("missing file name")?;
    let mut input = Inputs {
        args: vec![name.to_owned()],
        live_stdin,
        ..Inputs::default()
    };
    let mut supplied = false;
    while let Some(flag) = args.next() {
        match flag.as_str() {
            "--" => {
                input.args.extend(args);
                break;
            },
            "--stdin" if live_stdin => return Err("choose either --stdin or --live".into()),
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
            "--tcp" | "--tcp-listen" | "--udp" | "--udp-listen" | "--http" => {
                let grant = args
                    .next()
                    .ok_or_else(|| format!("missing value of {flag}"))?;
                let network = &mut input.network;
                match flag.as_str() {
                    "--tcp" => network.tcp.remote.push(grant.parse()?),
                    "--tcp-listen" => network.tcp.local.push(grant.parse()?),
                    "--udp" => network.udp.remote.push(grant.parse()?),
                    "--udp-listen" => network.udp.local.push(grant.parse()?),
                    _ => network.requests.push(grant.parse()?),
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
