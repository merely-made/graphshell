use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub schema: u32,
    pub id: String,
    pub revision: u64,
    pub entries: BTreeMap<String, Entry>,
    pub workspaces: BTreeMap<String, Workspace>,
    pub roles: BTreeMap<String, Contract>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contract {
    pub version: u32,
    pub input: String,
    pub output: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub workspace: String,
    pub input: String,
    pub output: String,
    pub steps: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Workspace {
    pub root: String,
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub settings: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub contract: Contract,
    pub generation: u64,
}

pub type Inventory = BTreeMap<String, Offer>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    Syntax(String),
    Invalid(String),
    Unknown(String),
    Incompatible(String),
    Reserved(String),
    Missing(String),
    Replaced(String),
    UnexpectedCompletion,
    Finished,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (reason, name) = match self {
            Self::Syntax(s) => ("cannot read application definition", s),
            Self::Invalid(s) => ("invalid application definition", s),
            Self::Unknown(s) => ("unresolved application reference", s),
            Self::Incompatible(s) => ("incompatible application contract", s),
            Self::Reserved(s) => ("host-reserved surface", s),
            Self::Missing(s) => ("required operation unavailable", s),
            Self::Replaced(s) => ("operation changed after admission", s),
            Self::UnexpectedCompletion => return f.write_str("unexpected application completion"),
            Self::Finished => return f.write_str("application workflow already finished"),
        };
        write!(f, "{reason}: {name}")
    }
}

impl std::error::Error for Refusal {}

fn name(key: &str) -> Result<(), Refusal> {
    if key.is_empty()
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-_".contains(&b))
    {
        return Err(Refusal::Invalid(key.into()));
    }
    Ok(())
}

fn required<'a, T>(table: &'a BTreeMap<String, T>, key: &str) -> Result<&'a T, Refusal> {
    table.get(key).ok_or_else(|| Refusal::Unknown(key.into()))
}

impl Definition {
    pub fn read(source: &str) -> Result<Self, Refusal> {
        let value: Self = toml::from_str(source).map_err(|e| Refusal::Syntax(e.to_string()))?;
        value.validate()?;
        Ok(value)
    }

    fn validate(&self) -> Result<(), Refusal> {
        name(&self.id)?;
        if self.schema != 1 || self.revision == 0 || self.entries.is_empty() {
            return Err(Refusal::Invalid(self.id.clone()));
        }
        for (key, role) in &self.roles {
            name(key)?;
            name(&role.input)?;
            name(&role.output)?;
            if role.version == 0 {
                return Err(Refusal::Invalid(key.clone()));
            }
        }
        for (key, workspace) in &self.workspaces {
            name(key)?;
            let mut slots = BTreeSet::new();
            for slot in std::iter::once(&workspace.root).chain(&workspace.tools) {
                if slot.starts_with("host.") {
                    return Err(Refusal::Reserved(slot.clone()));
                }
                required(&self.roles, slot)?;
                if !slots.insert(slot) {
                    return Err(Refusal::Invalid(slot.clone()));
                }
            }
        }
        for (key, entry) in &self.entries {
            name(key)?;
            required(&self.workspaces, &entry.workspace)?;
            let mut kind = &entry.input;
            if entry.steps.is_empty() {
                return Err(Refusal::Invalid(key.clone()));
            }
            for step in &entry.steps {
                let role = required(&self.roles, step)?;
                if *kind != role.input {
                    return Err(Refusal::Incompatible(step.clone()));
                }
                kind = &role.output;
            }
            if *kind != entry.output {
                return Err(Refusal::Incompatible(key.clone()));
            }
        }
        Ok(())
    }

    pub fn prepare(&self, key: &str, available: &Inventory) -> Result<Prepared, Refusal> {
        self.validate()?;
        let entry = required(&self.entries, key)?;
        let workspace = required(&self.workspaces, &entry.workspace)?;
        let mut bound = Inventory::new();
        let mut missing_tools = Vec::new();
        let mut bind = |role: &str| -> Result<(), Refusal> {
            let offer = available
                .get(role)
                .ok_or_else(|| Refusal::Missing(role.into()))?;
            if offer.contract != self.roles[role] {
                return Err(Refusal::Incompatible(role.into()));
            }
            bound.insert(role.to_owned(), offer.clone());
            Ok(())
        };
        bind(&workspace.root)?;
        for role in &entry.steps {
            bind(role)?;
        }
        for tool in &workspace.tools {
            if let Err(refusal) = bind(tool) {
                missing_tools.push(refusal);
            }
        }
        Ok(Prepared {
            application: self.id.clone(),
            revision: self.revision,
            entry: entry.clone(),
            workspace: workspace.clone(),
            bound,
            missing_tools,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    application: String,
    revision: u64,
    entry: Entry,
    workspace: Workspace,
    bound: Inventory,
    missing_tools: Vec<Refusal>,
}

impl Prepared {
    pub fn workspace(&self) -> &Workspace {
        &self.workspace
    }

    pub fn missing_tools(&self) -> &[Refusal] {
        &self.missing_tools
    }

    pub fn available(&self, role: &str) -> bool {
        self.bound.contains_key(role)
    }

    fn verify(&self, current: &Inventory) -> Result<(), Refusal> {
        for (name, offer) in &self.bound {
            if current.get(name) != Some(offer) {
                return Err(Refusal::Replaced(name.clone()));
            }
        }
        Ok(())
    }

    pub fn start<T: Payload>(
        self,
        current: &Inventory,
        invocation: u64,
        input: T,
    ) -> Result<Run<T>, Refusal> {
        self.verify(current)?;
        if input.kind() != self.entry.input {
            return Err(Refusal::Incompatible(self.entry.input));
        }
        Ok(Run {
            prepared: self,
            invocation,
            cursor: 0,
            state: State::Ready(input),
        })
    }
}

pub trait Payload {
    fn kind(&self) -> &str;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    pub application: String,
    pub revision: u64,
    pub invocation: u64,
    pub step: usize,
    pub role: String,
    pub generation: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Request<T> {
    pub ticket: Ticket,
    pub input: T,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome<T> {
    Completed(T),
    Rejected(String),
    Failed(String),
    Cancelled,
    Unavailable(String),
    Stale,
}

enum State<T> {
    Ready(T),
    Pending(Ticket),
    Ended(Outcome<T>),
}

pub struct Run<T> {
    prepared: Prepared,
    invocation: u64,
    cursor: usize,
    state: State<T>,
}

impl<T: Payload> Run<T> {
    pub fn plan(&self) -> &Prepared {
        &self.prepared
    }

    pub fn outcome(&self) -> Option<&Outcome<T>> {
        match &self.state {
            State::Ended(result) => Some(result),
            _ => None,
        }
    }

    fn verify(&mut self, current: &Inventory) -> Result<(), Refusal> {
        self.prepared.verify(current).inspect_err(|_| {
            self.state = State::Ended(Outcome::Stale);
        })
    }

    pub fn dispatch(&mut self, current: &Inventory) -> Result<Option<Request<T>>, Refusal> {
        if !matches!(self.state, State::Ready(_)) {
            return Ok(None);
        }
        self.verify(current)?;
        let role = &self.prepared.entry.steps[self.cursor];
        let ticket = Ticket {
            application: self.prepared.application.clone(),
            revision: self.prepared.revision,
            invocation: self.invocation,
            step: self.cursor,
            role: role.clone(),
            generation: self.prepared.bound[role].generation,
        };
        let State::Ready(input) =
            std::mem::replace(&mut self.state, State::Pending(ticket.clone()))
        else {
            unreachable!()
        };
        Ok(Some(Request { ticket, input }))
    }

    pub fn complete(
        &mut self,
        current: &Inventory,
        ticket: Ticket,
        outcome: Outcome<T>,
    ) -> Result<(), Refusal> {
        match &self.state {
            State::Pending(waiting) if waiting == &ticket => {},
            State::Ended(_) => return Err(Refusal::Finished),
            _ => return Err(Refusal::UnexpectedCompletion),
        }
        self.verify(current)?;
        if let Outcome::Completed(value) = &outcome {
            if value.kind() != self.prepared.bound[&ticket.role].contract.output {
                return Err(Refusal::Incompatible(ticket.role));
            }
            self.cursor += 1;
        }
        self.state = match outcome {
            Outcome::Completed(value) if self.cursor < self.prepared.entry.steps.len() => {
                State::Ready(value)
            },
            end => State::Ended(end),
        };
        Ok(())
    }
}
