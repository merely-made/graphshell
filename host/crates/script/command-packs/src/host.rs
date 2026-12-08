// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! An app's installed packs (Knot macro packs D4, lifted from Turnstone's
//! command packs CP4 host): one registry, its runner, and the pack list the
//! app keeps under `<data_root>/command-packs/installed.json`, with levels,
//! refusal history and each pack's last failed reload.
//!
//! The host is app-neutral: the app names its data root and the argument
//! schema of the invocations a run collects, offers its own commands, lists
//! the pack commands on its targets and dispatches what a run returns.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use document_host::mod_loader::{AdmissionLevel, Contribution, ModRegistry};
use hest::Invocation;
use hest::menu::{Command, CommandSet};
use serde::{Deserialize, Serialize};

use crate::{CommandContext, PackRunner};

const INSTALLED_FILE: &str = "installed.json";
/// The directory under the data root that holds the pack list.
pub const PACKS_DIR: &str = "command-packs";
const HISTORY: usize = 8;

/// A pack's admission level, as the manager names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    Conformant,
    Dev,
}

impl Level {
    pub fn label(self) -> &'static str {
        match self {
            Self::Conformant => "Conformant",
            Self::Dev => "Dev mode",
        }
    }

    pub fn admission(self) -> AdmissionLevel {
        match self {
            Self::Conformant => AdmissionLevel::Conformant,
            Self::Dev => AdmissionLevel::DevMode,
        }
    }

    pub fn other(self) -> Self {
        match self {
            Self::Conformant => Self::Dev,
            Self::Dev => Self::Conformant,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Installed {
    root: PathBuf,
    level: Level,
}

/// One pack as a manager shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackRow {
    pub id: String,
    /// The manifest's display name, or the id when it has none.
    pub name: String,
    pub level: Level,
    pub status: String,
    pub commands: Vec<String>,
    pub grants: String,
    pub last_failure: Option<String>,
}

/// What a manager shows: installed packs and the pack folders in the packs
/// directory that are not installed yet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackListing {
    pub rows: Vec<PackRow>,
    pub available: Vec<PathBuf>,
}

/// One accepted run: the requests it made and what ran to make them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackRun {
    pub invocations: Vec<Invocation>,
    /// The pack's id (its manifest `mod_id`).
    pub pack: String,
    /// The pack's display name, or its id.
    pub pack_name: String,
    /// The command's manifest label.
    pub label: String,
    pub level: Level,
    /// Lowercase hex SHA-256 of the source text that ran: the admitted text
    /// for a conformant pack, the bytes read for this run in dev mode.
    pub source_sha256: String,
}

#[derive(Default)]
struct State {
    installed: BTreeMap<String, Installed>,
    failures: BTreeMap<String, String>,
    refusals: VecDeque<String>,
}

/// The registry, its runner and the app-owned pack list.
pub struct PackHost {
    directory: PathBuf,
    commands: Arc<Mutex<CommandSet>>,
    runner: Arc<PackRunner>,
    registry: Mutex<ModRegistry>,
    state: Mutex<State>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl PackHost {
    /// A host over `data_root/command-packs` whose runs collect invocations
    /// under `schema`, reinstalling the packs its list names. A pack that no
    /// longer admits is noted, not fatal.
    pub fn open(data_root: &Path, schema: &str) -> Self {
        let commands = Arc::new(Mutex::new(CommandSet::new()));
        let runner = Arc::new(PackRunner::new(commands.clone(), schema));
        let registry = ModRegistry::new().with_lua_runtime(runner.clone());
        let host = Self {
            directory: data_root.join(PACKS_DIR),
            commands,
            runner,
            registry: Mutex::new(registry),
            state: Mutex::new(State::default()),
        };
        host.load_list();
        host
    }

    /// The packs directory, `<data_root>/command-packs`.
    pub fn directory(&self) -> &Path {
        &self.directory
    }

    fn list_path(&self) -> PathBuf {
        self.directory.join(INSTALLED_FILE)
    }

    fn load_list(&self) {
        let Ok(bytes) = std::fs::read(self.list_path()) else {
            return;
        };
        match serde_json::from_slice::<Vec<Installed>>(&bytes) {
            Ok(list) => {
                for pack in list {
                    if let Err(error) = self.install(&pack.root, pack.level) {
                        self.note(format!("startup: {error}"));
                    }
                }
            },
            Err(error) => self.note(format!("startup: {INSTALLED_FILE} unreadable: {error}")),
        }
    }

    fn save_list(&self, state: &State) {
        let list: Vec<&Installed> = state.installed.values().collect();
        let write = || -> std::io::Result<()> {
            std::fs::create_dir_all(&self.directory)?;
            std::fs::write(self.list_path(), serde_json::to_vec_pretty(&list)?)
        };
        if let Err(error) = write() {
            tracing::warn!(%error, "could not save the command pack list");
        }
    }

    fn note(&self, line: String) {
        let mut state = lock(&self.state);
        state.refusals.push_front(line);
        state.refusals.truncate(HISTORY);
    }

    /// Install the pack at `root` at `level`; the new pack's id.
    ///
    /// # Errors
    ///
    /// The admission or activation refusal, also kept in the history.
    pub fn install(&self, root: &Path, level: Level) -> Result<String, String> {
        let result = lock(&self.registry).install_lua_pack(root, level.admission());
        match result {
            Ok(id) => {
                let mut state = lock(&self.state);
                state.failures.remove(&id);
                state.installed.insert(
                    id.clone(),
                    Installed {
                        root: root.to_path_buf(),
                        level,
                    },
                );
                self.save_list(&state);
                Ok(id)
            },
            Err(error) => {
                let line = format!("install {}: {error}", root.display());
                self.note(line.clone());
                Err(line)
            },
        }
    }

    /// Re-admit and swap in pack `id`; a failure leaves the last good version
    /// active and is kept as the pack's last failed reload.
    ///
    /// # Errors
    ///
    /// Why the reload failed.
    pub fn reload(&self, id: &str) -> Result<(), String> {
        let result = lock(&self.registry).reload_lua_pack(id);
        let mut state = lock(&self.state);
        match result {
            Ok(()) => {
                state.failures.remove(id);
                Ok(())
            },
            Err(error) => {
                let text = error.to_string();
                state.failures.insert(id.to_string(), text.clone());
                Err(format!("reload {id}: {text}"))
            },
        }
    }

    /// Reload every installed pack; the failures, one line each.
    pub fn reload_all(&self) -> Vec<String> {
        let ids: Vec<String> = lock(&self.state).installed.keys().cloned().collect();
        ids.iter().filter_map(|id| self.reload(id).err()).collect()
    }

    /// Unload pack `id` and drop it from the list.
    ///
    /// # Errors
    ///
    /// An unknown pack, or commands that would not unregister.
    pub fn unload(&self, id: &str) -> Result<(), String> {
        lock(&self.registry)
            .unload_lua_pack(id)
            .map_err(|error| format!("unload {id}: {error}"))?;
        let mut state = lock(&self.state);
        state.installed.remove(id);
        state.failures.remove(id);
        self.save_list(&state);
        Ok(())
    }

    /// Move pack `id` to `level`: unload and install again from its root.
    /// A refusal at the new level puts the old one back.
    ///
    /// # Errors
    ///
    /// An unknown pack, or the refusal at the new level.
    pub fn set_level(&self, id: &str, level: Level) -> Result<(), String> {
        let Some(old) = lock(&self.state).installed.get(id).cloned() else {
            return Err(format!("no pack {id}"));
        };
        if old.level == level {
            return Ok(());
        }
        self.unload(id)?;
        match self.install(&old.root, level) {
            Ok(_) => Ok(()),
            Err(error) => {
                let _ = self.install(&old.root, old.level);
                lock(&self.state)
                    .failures
                    .insert(id.to_string(), error.clone());
                Err(error)
            },
        }
    }

    /// The pack commands listed on `target` (command packs D13, D14).
    pub fn commands_for(&self, target: &str) -> Vec<Command> {
        self.runner.commands_for(target)
    }

    /// Offer the host's commands to packs: a pack may only request a command
    /// the host declares, and its effect class is the host's word.
    pub fn offer(&self, host: &CommandSet) {
        let pack_ids: Vec<String> = {
            let registry = lock(&self.registry);
            lock(&self.state)
                .installed
                .keys()
                .filter_map(|id| registry.lua_pack(id))
                .flat_map(|pack| pack.manifest.contributes.iter())
                .filter_map(|c| match c {
                    Contribution::Command { id, .. } => Some(id.clone()),
                    _ => None,
                })
                .collect()
        };
        let mut set = lock(&self.commands);
        for command in host.commands() {
            if !pack_ids.contains(&command.id) {
                set.register(command.clone());
            }
        }
    }

    /// Run pack command `id`; a refusal is kept for the status view.
    ///
    /// # Errors
    ///
    /// The refusal, worded for the status view.
    pub fn run(&self, id: &str, context: &CommandContext) -> Result<Vec<Invocation>, String> {
        self.run_detailed(id, context).map(|run| run.invocations)
    }

    /// Run pack command `id` and say what ran: the pack, its level and the
    /// hash of the source text, for a host that records provenance.
    ///
    /// # Errors
    ///
    /// As [`run`](Self::run).
    pub fn run_detailed(&self, id: &str, context: &CommandContext) -> Result<PackRun, String> {
        let refused = |why: String| {
            let line = format!("{id} refused: {why}");
            self.note(line.clone());
            line
        };
        let (invocations, source) = self
            .runner
            .run_with_source(id, context)
            .map_err(|refusal| refused(refusal.to_string()))?;
        let pack = self.runner.pack_of(id).unwrap_or_default();
        let (pack_name, label) = {
            let registry = lock(&self.registry);
            let manifest = registry.lua_pack(&pack).map(|p| &p.manifest);
            let label = manifest
                .into_iter()
                .flat_map(|m| m.contributes.iter())
                .find_map(|c| match c {
                    Contribution::Command { id: cid, label, .. } if cid == id => {
                        Some(label.clone())
                    },
                    _ => None,
                })
                .unwrap_or_else(|| id.to_string());
            let name = manifest
                .map(|m| display_name(&m.display_name, &pack))
                .unwrap_or_else(|| pack.clone());
            (name, label)
        };
        let level = lock(&self.state)
            .installed
            .get(&pack)
            .map_or(Level::Conformant, |installed| installed.level);
        Ok(PackRun {
            invocations,
            pack,
            pack_name,
            label,
            level,
            source_sha256: sha256_hex(source.as_bytes()),
        })
    }

    /// Record a refusal found while dispatching what a pack asked for.
    pub fn note_refusal(&self, line: String) {
        self.note(line);
    }

    /// Recent refusals, newest first.
    pub fn refusals(&self) -> Vec<String> {
        lock(&self.state).refusals.iter().cloned().collect()
    }

    /// What the pack status view shows: recent refusals, newest first, then
    /// each pack's last failed reload.
    pub fn status_lines(&self) -> Vec<String> {
        let state = lock(&self.state);
        let mut lines: Vec<String> = state.refusals.iter().cloned().collect();
        lines.extend(
            state
                .failures
                .iter()
                .map(|(id, why)| format!("last reload of {id} failed: {why}")),
        );
        if lines.is_empty() {
            lines.push("No command pack refusals".into());
        }
        lines
    }

    /// Installed packs, and pack folders in the packs directory not yet installed.
    pub fn listing(&self) -> PackListing {
        let installed: Vec<PathBuf> = lock(&self.state)
            .installed
            .values()
            .map(|pack| pack.root.clone())
            .collect();
        let mut available: Vec<PathBuf> = std::fs::read_dir(&self.directory)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.join("mod.toml").is_file() && !installed.contains(path))
            .collect();
        available.sort();
        PackListing {
            rows: self.rows(),
            available,
        }
    }

    /// The manager's rows, one per installed pack.
    pub fn rows(&self) -> Vec<PackRow> {
        let registry = lock(&self.registry);
        let state = lock(&self.state);
        state
            .installed
            .iter()
            .filter_map(|(id, installed)| {
                let pack = registry.lua_pack(id)?;
                let grants = &pack.manifest.grants;
                let mut parts: Vec<String> =
                    grants.classes.iter().map(|c| format!("{c:?}")).collect();
                parts.extend(grants.commands.iter().cloned());
                Some(PackRow {
                    id: id.clone(),
                    name: display_name(&pack.manifest.display_name, id),
                    level: installed.level,
                    status: registry
                        .get_status(id)
                        .map_or_else(|| "unknown".into(), |s| format!("{s:?}")),
                    commands: pack
                        .manifest
                        .contributes
                        .iter()
                        .filter_map(|c| match c {
                            Contribution::Command { id, label, .. } => {
                                Some(format!("{label} ({id})"))
                            },
                            _ => None,
                        })
                        .collect(),
                    grants: if parts.is_empty() {
                        "none".into()
                    } else {
                        parts.join(", ")
                    },
                    last_failure: state.failures.get(id).cloned(),
                })
            })
            .collect()
    }
}

fn display_name(name: &str, id: &str) -> String {
    if name.trim().is_empty() {
        id.to_string()
    } else {
        name.to_string()
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
