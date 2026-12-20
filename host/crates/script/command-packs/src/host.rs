use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use document_host::mod_loader::{AdmissionLevel, Contribution, ModRegistry};
use hest::Invocation;
use hest::menu::{Command, CommandSet};
use serde::{Deserialize, Serialize};

use crate::{CommandContext, PackRunner};

const INSTALLED_FILE: &str = "installed.json";
pub const PACKS_DIR: &str = "command-packs";
const HISTORY: usize = 8;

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackRow {
    pub id: String,
    pub name: String,
    pub level: Level,
    pub status: String,
    pub commands: Vec<String>,
    pub grants: String,
    pub last_failure: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackListing {
    pub rows: Vec<PackRow>,
    pub available: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackRun {
    pub invocations: Vec<Invocation>,
    pub pack: String,
    pub pack_name: String,
    pub label: String,
    pub level: Level,
    pub source_sha256: String,
}

#[derive(Default)]
struct State {
    installed: BTreeMap<String, Installed>,
    failures: BTreeMap<String, String>,
    refusals: VecDeque<String>,
}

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

    pub fn reload_all(&self) -> Vec<String> {
        let ids: Vec<String> = lock(&self.state).installed.keys().cloned().collect();
        ids.iter().filter_map(|id| self.reload(id).err()).collect()
    }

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

    pub fn commands_for(&self, target: &str) -> Vec<Command> {
        self.runner.commands_for(target)
    }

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

    pub fn run(&self, id: &str, context: &CommandContext) -> Result<Vec<Invocation>, String> {
        self.run_detailed(id, context).map(|run| run.invocations)
    }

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

    pub fn note_refusal(&self, line: String) {
        self.note(line);
    }

    pub fn refusals(&self) -> Vec<String> {
        lock(&self.state).refusals.iter().cloned().collect()
    }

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
