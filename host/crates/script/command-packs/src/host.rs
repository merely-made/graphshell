use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use document_host::mod_loader::{
    AdmissionLevel, Contribution, DiagnosticSender, EmissionLoss, ModRegistry, PackContent,
};
use hest::Invocation;
use hest::menu::{Command, CommandSet};
use proofs::Hash;
use serde::{Deserialize, Serialize};

use crate::runs::{DEFAULT_RUNS_KEPT, RunLog, RunRecord, now_unix};
use crate::store::{Store, write_whole};
use crate::{CommandContext, PackRunner};

const INSTALLED_FILE: &str = "installed.json";
const RUNS_FILE: &str = "runs.jsonl";
const STORE_DIR: &str = "store";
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
    /// What was admitted. Absent in lists written before packs were pinned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    digest: Option<String>,
}

/// An installed pack that did not load. It stays in the list, and runs nothing,
/// until it is admitted again or forgotten.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldPack {
    pub root: PathBuf,
    pub level: Level,
    pub why: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackRow {
    pub id: String,
    pub name: String,
    pub level: Level,
    pub digest: String,
    pub status: String,
    pub commands: Vec<String>,
    pub grants: String,
    pub last_failure: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackListing {
    pub rows: Vec<PackRow>,
    pub available: Vec<PathBuf>,
    pub held: Vec<HeldPack>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackRun {
    pub invocations: Vec<Invocation>,
    pub pack: String,
    pub pack_name: String,
    pub label: String,
    pub level: Level,
    pub command: String,
    pub content: Arc<PackContent>,
}

/// What the app did with a run's requests.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunOutcome {
    pub target: Option<String>,
    pub changed: Vec<String>,
    pub receipt: Option<serde_json::Value>,
}

impl PackRun {
    /// The checksum of the whole pack as it ran.
    pub fn digest(&self) -> String {
        self.content.digest().to_oci()
    }
}

#[derive(Default)]
struct State {
    installed: BTreeMap<String, Installed>,
    held: Vec<(Installed, String)>,
    failures: BTreeMap<String, String>,
    refusals: VecDeque<String>,
}

pub struct PackHost {
    directory: PathBuf,
    commands: Arc<Mutex<CommandSet>>,
    runner: Arc<PackRunner>,
    registry: Mutex<ModRegistry>,
    state: Mutex<State>,
    store: Store,
    runs: Mutex<RunLog>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl PackHost {
    pub fn open(data_root: &Path, schema: &str) -> Self {
        Self::open_keeping(data_root, schema, DEFAULT_RUNS_KEPT)
    }

    /// Open with a chosen number of runs to remember.
    pub fn open_keeping(data_root: &Path, schema: &str, runs_kept: usize) -> Self {
        Self::build(data_root, schema, runs_kept, None)
    }

    pub fn open_reporting(
        data_root: &Path,
        schema: &str,
        runs_kept: usize,
        diagnostics: DiagnosticSender,
    ) -> Self {
        Self::build(data_root, schema, runs_kept, Some(diagnostics))
    }

    fn build(
        data_root: &Path,
        schema: &str,
        runs_kept: usize,
        diagnostics: Option<DiagnosticSender>,
    ) -> Self {
        let directory = data_root.join(PACKS_DIR);
        let commands = Arc::new(Mutex::new(CommandSet::new()));
        let runner = Arc::new(PackRunner::new(commands.clone(), schema));
        let mut registry = ModRegistry::new().with_lua_runtime(runner.clone());
        if let Some(sender) = diagnostics {
            registry = registry.with_diagnostics(sender);
        }
        let host = Self {
            store: Store::new(directory.join(STORE_DIR)),
            runs: Mutex::new(RunLog::open(directory.join(RUNS_FILE), runs_kept)),
            directory,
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

    pub fn diagnostic_loss(&self) -> EmissionLoss {
        lock(&self.registry).diagnostic_loss()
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
                    if let Err(why) = self.load(&pack) {
                        self.note(format!("startup: {}: {why}", pack.root.display()));
                        lock(&self.state).held.push((pack, why));
                    }
                }
                self.save_list(&lock(&self.state));
            },
            Err(error) => self.note(format!("startup: {INSTALLED_FILE} unreadable: {error}")),
        }
    }

    fn load(&self, pack: &Installed) -> Result<String, String> {
        let pin = match &pack.digest {
            Some(text) => Some(Hash::parse(text).map_err(|error| format!("{text}: {error}"))?),
            None => None,
        };
        let mut registry = lock(&self.registry);
        let id = registry
            .install_lua_pack_pinned(&pack.root, pack.level.admission(), pin.as_ref())
            .map_err(|error| error.to_string())?;
        let mut state = lock(&self.state);
        state.failures.remove(&id);
        state.held.retain(|(held, _)| held.root != pack.root);
        state.installed.insert(
            id.clone(),
            Installed {
                digest: digest_of(&registry, &id),
                ..pack.clone()
            },
        );
        Ok(id)
    }

    fn save_list(&self, state: &State) {
        let held = state.held.iter().map(|(pack, _)| pack);
        let list: Vec<&Installed> = state.installed.values().chain(held).collect();
        let write = || -> std::io::Result<()> {
            write_whole(&self.list_path(), &serde_json::to_vec_pretty(&list)?)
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

    /// Admit the pack as it is on disk now. This is also how a held pack is
    /// admitted again.
    pub fn install(&self, root: &Path, level: Level) -> Result<String, String> {
        self.install_as(&Installed {
            root: root.to_path_buf(),
            level,
            digest: None,
        })
    }

    fn install_as(&self, pack: &Installed) -> Result<String, String> {
        match self.load(pack) {
            Ok(id) => {
                self.save_list(&lock(&self.state));
                Ok(id)
            },
            Err(error) => {
                let line = format!("install {}: {error}", pack.root.display());
                self.note(line.clone());
                Err(line)
            },
        }
    }

    pub fn reload(&self, id: &str) -> Result<(), String> {
        let mut registry = lock(&self.registry);
        let result = registry.reload_lua_pack(id);
        let mut state = lock(&self.state);
        match result {
            Ok(()) => {
                state.failures.remove(id);
                if let Some(pack) = state.installed.get_mut(id) {
                    pack.digest = digest_of(&registry, id);
                }
                self.save_list(&state);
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

    /// Take a held pack out of the list. Its files stay.
    pub fn forget_held(&self, root: &Path) {
        let mut state = lock(&self.state);
        state.held.retain(|(pack, _)| pack.root != root);
        self.save_list(&state);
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
                let _ = self.install_as(&old);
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
        let (invocations, content) = self
            .runner
            .run_with_content(id, context)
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
            command: id.to_string(),
            content,
        })
    }

    /// Remember a run the app acted on, and keep the pack that did it.
    pub fn record_run(&self, run: &PackRun, outcome: RunOutcome) {
        let mut runs = lock(&self.runs);
        let record = RunRecord {
            at_unix: now_unix(),
            name: run.pack.clone(),
            digest: run.digest(),
            level: Some(run.level),
            command: run.command.clone(),
            target: outcome.target,
            changed: outcome.changed,
            receipt: outcome.receipt,
        };
        let saved = self
            .store
            .keep(&run.pack, &run.content)
            .and_then(|()| runs.push(record))
            .and_then(|dropped| {
                if dropped {
                    let named: BTreeSet<_> = runs.records().map(|r| r.digest.clone()).collect();
                    self.store.prune(&named)?;
                }
                Ok(())
            });
        if let Err(error) = saved {
            self.note(format!("{}: the run was not saved: {error}", run.command));
        }
    }

    /// Runs that changed this thing, newest first.
    pub fn runs_that_changed(&self, id: &str) -> Vec<RunRecord> {
        lock(&self.runs).that_changed(id)
    }

    /// Runs the app acted on, newest first, earlier sessions included.
    pub fn runs(&self) -> Vec<RunRecord> {
        lock(&self.runs).records().cloned().collect()
    }

    /// The exact files of a pack that ran.
    pub fn kept_pack(&self, digest: &str) -> Result<PackContent, String> {
        self.store.open(digest)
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
        let (installed, held) = {
            let state = lock(&self.state);
            let listed = state.installed.values().chain(state.held.iter().map(|(pack, _)| pack));
            let installed: Vec<PathBuf> = listed.map(|pack| pack.root.clone()).collect();
            let held = state.held.iter().map(|(pack, why)| HeldPack {
                root: pack.root.clone(),
                level: pack.level,
                why: why.clone(),
            });
            (installed, held.collect())
        };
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
            held,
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
                    digest: pack.content.digest().to_oci(),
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

fn digest_of(registry: &ModRegistry, id: &str) -> Option<String> {
    registry.lua_pack(id).map(|pack| pack.content.digest().to_oci())
}
