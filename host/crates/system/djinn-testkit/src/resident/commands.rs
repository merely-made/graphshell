// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::*;

impl Resident {
    /// A guarded command for `program`, with this resident's environment.
    /// Refused before anything spawns when a wall would be crossed.
    pub fn command(&self, program: &Path, args: &[String]) -> Result<Command, Refusal> {
        self.guarded(SpawnKind::Command, program, args)
    }

    /// Run a guarded one-shot command in the run's job and collect its output.
    pub fn output(&self, program: &Path, args: &[String]) -> Result<Output, HarnessError> {
        let mut child = self.spawn(program, args)?;
        let mut stdout = child.stdout.take().unwrap();
        let mut stderr = child.stderr.take().unwrap();
        let out = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stdout.read_to_end(&mut bytes);
            bytes
        });
        let err = std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stderr.read_to_end(&mut bytes);
            bytes
        });
        let deadline = Instant::now() + COMMAND_PATIENCE;
        let status = loop {
            if let Some(status) = child.try_wait()? {
                break status;
            }
            if Instant::now() >= deadline {
                let _ = child.kill();
                break child.wait()?;
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        Ok(Output {
            status,
            stdout: out.join().unwrap_or_default(),
            stderr: err.join().unwrap_or_default(),
        })
    }

    pub(super) fn management_args(&self, args: &[&str]) -> Vec<String> {
        let mut all = vec!["--dir".to_string(), self.vault_dir().display().to_string()];
        if let Some(profile) = &self.profile {
            all.extend(["--profile".to_string(), profile.clone()]);
        }
        all.extend(args.iter().map(|arg| arg.to_string()));
        all
    }
}
