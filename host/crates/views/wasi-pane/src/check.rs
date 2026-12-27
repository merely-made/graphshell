//! File I/O, adaptation and compilation are deliberately off the presentation thread.
//! Dropping the ticket discards its result. A check worker cannot start a guest.
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use wasi_host::{Artifact, Binding, Command, Identity, Inputs, MAX_COMPONENT_BYTES};

#[derive(Debug)]
pub struct Report {
    pub identity: Identity,
    pub imports: Vec<String>,
    pub exports: Vec<String>,
    pub unavailable: Option<String>,
}

pub(crate) struct Checked {
    pub report: Report,
    pub command: Option<Command>,
}

pub(crate) fn check(path: &Path) -> Result<Checked, String> {
    // Refuse named pipes and devices before opening, then verify the opened
    // handle too. Only the bytes of this bounded snapshot reach the compiler.
    if !path.is_file() {
        return Err("Choose a regular local WebAssembly file.".into());
    }
    let file = File::open(path).map_err(|e| e.to_string())?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("The selected file is no longer a regular file.".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_COMPONENT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let artifact = Artifact::inspect(&bytes)
        .map_err(|e| e.to_string())?
        .as_command();
    let (command, unavailable) = match Command::prepare(&artifact) {
        Ok(command) => (Some(command), None),
        Err(reason) => (None, Some(format!("{reason:#}"))),
    };
    Ok(Checked {
        report: Report {
            identity: artifact.identity().clone(),
            imports: artifact.imports().to_vec(),
            exports: artifact.exports().to_vec(),
            unavailable,
        },
        command,
    })
}

pub(crate) struct Ticket {
    pub dispatch: Option<(Binding, Inputs)>,
    results: Receiver<Result<Checked, String>>,
}

impl Ticket {
    pub fn start(path: PathBuf, dispatch: Option<(Binding, Inputs)>) -> Result<Self, String> {
        let (send, results) = channel();
        std::thread::Builder::new()
            .name("wasi-check".into())
            .spawn(move || {
                let _ = send.send(check(&path));
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { dispatch, results })
    }

    pub fn take_result(&self) -> Option<Result<Checked, String>> {
        match self.results.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Disconnected) => Some(Err("Program check interrupted.".into())),
            Err(TryRecvError::Empty) => None,
        }
    }
}
