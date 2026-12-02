// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! A child process run to completion under a deadline, every arm's way of
//! calling the service manager, the resident and the agent.

use std::io::{self, Read};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use crate::files::MAX_BINARY;
use crate::{Result, refuse};

/// The child's output when it succeeded; its status and error text when not.
pub fn checked(output: Output, what: &str) -> Result<Output> {
    if output.status.success() {
        Ok(output)
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(refuse!(
            "{what} failed ({}): {}",
            output.status,
            stderr.trim()
        ))
    }
}

/// Run `command` to completion within `limit`, feeding it `input`, killing
/// it past the limit.
pub fn run(mut command: Command, input: Option<&mut dyn Read>, limit: Duration) -> Result<Output> {
    if input.is_some() {
        command.stdin(Stdio::piped());
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let (Some(mut stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(refuse!("the child's output was not piped"));
    };
    let out = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stdout.read_to_end(&mut bytes).map(|_| bytes)
    });
    let err = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        stderr.read_to_end(&mut bytes).map(|_| bytes)
    });
    if let Some(input) = input {
        let Some(mut stdin) = child.stdin.take() else {
            return Err(refuse!("the child's input was not piped"));
        };
        let copied = io::copy(&mut input.take(MAX_BINARY + 1), &mut stdin);
        drop(stdin);
        if let Err(error) = copied {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error.into());
        }
    }
    let deadline = Instant::now() + limit;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(refuse!(
                "{:?} did not finish within {limit:?}",
                command.get_program()
            ));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let joined = |handle: std::thread::JoinHandle<io::Result<Vec<u8>>>| {
        handle.join().unwrap_or_else(|_| Ok(Vec::new()))
    };
    Ok(Output {
        status,
        stdout: joined(out)?,
        stderr: joined(err)?,
    })
}
