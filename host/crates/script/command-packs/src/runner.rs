use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use document_host::mod_loader::{
    AdmittedPack, Contribution, Grants, LuaPackRuntime, PackContent, portable,
};
use hest::menu::{Command, CommandSet};
use hest::{EffectClass, Invocation};
use script_didge::{Budget, CommandLimits, DEFAULT_MAX_OPS, collect_invocations_with_context};

use crate::CommandContext;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackLimits {
    pub budget: Budget,
    pub commands: CommandLimits,
}

impl Default for PackLimits {
    fn default() -> Self {
        Self {
            budget: Budget::Steps(DEFAULT_MAX_OPS),
            commands: CommandLimits::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    UnknownCommand { id: String },
    SourceUnreadable { id: String, why: String },
    Script { id: String, why: String },
    NotGranted {
        pack: String,
        id: String,
        class: EffectClass,
    },
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownCommand { id } => write!(f, "no pack command {id}"),
            Self::SourceUnreadable { id, why } => write!(f, "{id}: source unreadable: {why}"),
            Self::Script { id, why } => write!(f, "{id}: {why}"),
            Self::NotGranted { pack, id, class } => write!(
                f,
                "pack {pack} is not granted {id}: neither the command nor its class {class:?}"
            ),
        }
    }
}

impl std::error::Error for Refusal {}

#[derive(Clone)]
struct Entry {
    pack: String,
    root: PathBuf,
    source: String,
    targets: Vec<String>,
    pinned: Option<String>,
    content: Arc<PackContent>,
    grants: Grants,
}

pub struct PackRunner {
    commands: Arc<Mutex<CommandSet>>,
    schema: String,
    limits: PackLimits,
    entries: Mutex<BTreeMap<String, Entry>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl PackRunner {
    pub fn new(commands: Arc<Mutex<CommandSet>>, schema: impl Into<String>) -> Self {
        Self {
            commands,
            schema: schema.into(),
            limits: PackLimits::default(),
            entries: Mutex::new(BTreeMap::new()),
        }
    }

    pub fn with_limits(mut self, limits: PackLimits) -> Self {
        self.limits = limits;
        self
    }

    fn replace_locked(
        &self,
        old_ids: &[String],
        pack: &AdmittedPack,
    ) -> Result<Vec<String>, String> {
        let mut commands = lock(&self.commands);
        let mut entries = lock(&self.entries);
        let fresh = pack_commands(pack);
        for (command, _) in &fresh {
            if commands.get(&command.id).is_some() && !old_ids.contains(&command.id) {
                return Err(format!("command {} is already registered", command.id));
            }
        }
        for id in old_ids {
            commands.unregister(id);
            entries.remove(id);
        }
        let mut done = Vec::new();
        for (command, entry) in fresh {
            done.push(command.id.clone());
            entries.insert(command.id.clone(), entry);
            commands.register(command);
        }
        Ok(done)
    }

    pub fn commands_for(&self, target: &str) -> Vec<Command> {
        let commands = lock(&self.commands);
        let entries = lock(&self.entries);
        entries
            .iter()
            .filter(|(_, e)| e.targets.is_empty() || e.targets.iter().any(|t| t == target))
            .filter_map(|(id, _)| commands.get(id).cloned())
            .collect()
    }

    pub fn run(
        &self,
        command_id: &str,
        context: &CommandContext,
    ) -> Result<Vec<Invocation>, Refusal> {
        self.run_with_content(command_id, context)
            .map(|(invocations, _)| invocations)
    }

    pub fn pack_of(&self, command_id: &str) -> Option<String> {
        lock(&self.entries)
            .get(command_id)
            .map(|entry| entry.pack.clone())
    }

    /// Run a command, and return the exact pack that ran.
    pub fn run_with_content(
        &self,
        command_id: &str,
        context: &CommandContext,
    ) -> Result<(Vec<Invocation>, Arc<PackContent>), Refusal> {
        let entry = lock(&self.entries).get(command_id).cloned();
        let entry = entry.ok_or_else(|| Refusal::UnknownCommand {
            id: command_id.to_string(),
        })?;
        let id = command_id.to_string();
        let (source, content) = match entry.pinned.clone() {
            Some(text) => (text, entry.content),
            None => {
                let content = entry.content.reread(&entry.root);
                let unreadable = |why: String| Refusal::SourceUnreadable {
                    id: id.clone(),
                    why,
                };
                let bytes = content
                    .files()
                    .get(&portable(Path::new(&entry.source)))
                    .ok_or_else(|| unreadable(format!("{} cannot be read", entry.source)))?;
                let text = String::from_utf8(bytes.clone())
                    .map_err(|error| unreadable(error.to_string()))?;
                (text, Arc::new(content))
            },
        };
        let offered = lock(&self.commands).clone();
        let invocations = collect_invocations_with_context(
            &source,
            &offered,
            &self.schema,
            self.limits.budget,
            self.limits.commands,
            &context.to_script_value(),
        )
        .map_err(|why| Refusal::Script { id, why })?;
        for invocation in &invocations {
            let declared = offered.get(&invocation.id);
            let class = declared.map_or(invocation.effect, |declared| declared.effect);
            let granted = declared.is_some()
                && (entry.grants.commands.contains(&invocation.id)
                    || entry.grants.classes.contains(&class));
            if !granted {
                return Err(Refusal::NotGranted {
                    pack: entry.pack,
                    id: invocation.id.clone(),
                    class,
                });
            }
        }
        Ok((invocations, content))
    }
}

fn pack_commands(pack: &AdmittedPack) -> Vec<(Command, Entry)> {
    let mod_id = &pack.manifest.mod_id;
    let content = Arc::new(pack.content.clone());
    let mut out = Vec::new();
    for contribution in &pack.manifest.contributes {
        let Contribution::Command {
            id,
            label,
            effect,
            source,
            targets,
        } = contribution
        else {
            continue;
        };
        let entry = Entry {
            pack: mod_id.clone(),
            root: pack.root.clone(),
            source: source.clone(),
            targets: targets.clone(),
            pinned: pack.sources.get(source).cloned(),
            content: content.clone(),
            grants: pack.manifest.grants.clone(),
        };
        out.push((Command::new(id, label, mod_id, *effect), entry));
    }
    out
}

impl LuaPackRuntime for PackRunner {
    fn activate(&self, pack: &AdmittedPack) -> Result<Vec<String>, String> {
        self.replace_locked(&[], pack)
    }

    fn replace(&self, old: &AdmittedPack, new: &AdmittedPack) -> Result<Vec<String>, String> {
        let old_ids: Vec<String> = pack_commands(old)
            .into_iter()
            .map(|(command, _)| command.id.clone())
            .collect();
        self.replace_locked(&old_ids, new)
    }

    fn unregister(&self, command_id: &str) -> Result<(), String> {
        let mut commands = lock(&self.commands);
        let mut entries = lock(&self.entries);
        if entries.remove(command_id).is_some() {
            commands.unregister(command_id);
        }
        Ok(())
    }
}
