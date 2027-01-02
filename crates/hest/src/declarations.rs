//! Durable declarations are data. Inspecting or restoring one never calls a provider.
//! Admission of publishers, providers and live targets belongs to the embedding host.
use crate::EffectClass;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, Eq, Ord, PartialEq, PartialOrd, Hash)]
#[serde(deny_unknown_fields)]
pub struct Version {
    pub major: u16,
    pub minor: u16,
}

impl Version {
    pub const FIRST: Self = Self { major: 1, minor: 0 };
}

/// Never an ordinal in a menu, WIT table or projected frame.
#[derive(Clone, Debug, Deserialize, Serialize, Eq, Ord, PartialEq, PartialOrd, Hash)]
#[serde(deny_unknown_fields)]
pub struct Reference {
    pub id: String,
    pub version: Version,
}

impl Reference {
    pub fn first(id: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            version: Version::FIRST,
        }
    }

    pub fn namespace(&self) -> Option<&str> {
        let (namespace, key) = self.id.split_once(':')?;
        (!namespace.is_empty()
            && !key.is_empty()
            && !self.id.chars().any(char::is_whitespace)
            && !key.contains(':'))
        .then_some(namespace)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Subject {
    pub role: String,
    pub kind: String,
    pub min: u32,
    pub max: Option<u32>,
}

/// Names refer to owner types. No replicated record layouts in this contract.
#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum Kind {
    Command {
        input: String,
        result: Option<String>,
        effect: EffectClass,
        destructive: bool,
    },
    Reading {
        value: String,
        unit: Option<String>,
        frame: Option<String>,
        updates: String,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Signature {
    pub subjects: Vec<Subject>,
    pub kind: Kind,
    /// Versioned role and operation for a component boundary; local operations may omit it.
    pub wit: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Declaration {
    pub operation: Reference,
    pub meaning: String,
    pub signature: Signature,
    pub label: String,
    /// Explicit, direct promises. Compatibility is never inferred from a minor number.
    #[serde(default)]
    pub accepts: BTreeSet<Version>,
    /// May a host keep the public label for repair while offline?
    #[serde(default)]
    pub retain_label: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Package {
    pub schema: u16,
    pub owner: String,
    pub declarations: Vec<Declaration>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, Eq, PartialEq)]
pub enum ProviderRule {
    #[default]
    Follow,
    Pin(String),
}

/// The embedding surface stores its own target and argument rules. No target
/// token, focus, grant, receipt or live values are serializable through this type.
#[derive(Clone, Debug, Deserialize, Serialize, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Saved {
    pub operation: Reference,
    pub provider: ProviderRule,
    pub signature: Signature,
    /// Fingerprint of the publisher and declared meaning, never of a label,
    /// target or runtime value. Check even across a cold catalog replacement.
    pub meaning_id: [u8; 32],
    pub explanation: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Provider {
    pub key: String,
    pub implementation: Version,
    pub generation: u64,
    pub operation: Reference,
    pub signature: Signature,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Resolution {
    pub implementation: Version,
    pub operation: Reference,
    pub provider: String,
    pub generation: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    Malformed,
    Namespace,
    UnknownType,
    Conflict,
    Missing,
    Incompatible,
    Unavailable,
    Stale,
}

/// Admitted declarations and implementations are distinct. A caller
/// chooses the current default for each operation, not registration order.
#[derive(Debug, Default)]
pub struct Catalog {
    owners: BTreeMap<String, String>,
    entries: BTreeMap<Reference, Declaration>,
    providers: BTreeMap<(Reference, String), Provider>,
    generations: BTreeMap<(Reference, String), u64>,
}

fn nonempty(s: &str) -> bool {
    !s.trim().is_empty()
}

impl Signature {
    fn valid(&self) -> bool {
        let mut seen = BTreeSet::new();
        self.wit.as_deref().is_none_or(nonempty)
            && self.subjects.iter().all(|s| {
                nonempty(&s.role)
                    && nonempty(&s.kind)
                    && seen.insert(&s.role)
                    && s.max.is_none_or(|max| max >= s.min && max != 0)
            })
            && match &self.kind {
                Kind::Command { input, result, .. } => {
                    nonempty(input) && result.as_deref().is_none_or(nonempty)
                },
                Kind::Reading {
                    value,
                    unit,
                    frame,
                    updates,
                } => {
                    nonempty(value)
                        && nonempty(updates)
                        && unit.as_deref().is_none_or(nonempty)
                        && frame.as_deref().is_none_or(nonempty)
                },
            }
    }
}

impl Catalog {
    /// Install an entire package atomically. Pass the authenticated publisher,
    /// its admitted namespace, and the host's type checker for this bundle.
    /// # Errors
    /// Rejects untrusted, duplicate, conflicting or unresolved declarations.
    pub fn publish(
        &mut self,
        package: Package,
        publisher: &str,
        namespace: &str,
        mut types: impl FnMut(&Signature) -> bool,
    ) -> Result<(), Refusal> {
        if !nonempty(publisher)
            || publisher != package.owner
            || self
                .owners
                .get(namespace)
                .is_some_and(|old| old != publisher)
        {
            return Err(Refusal::Namespace);
        }
        if package.schema != 1 || package.declarations.is_empty() {
            return Err(Refusal::Malformed);
        }
        let mut seen = BTreeSet::new();
        for d in &package.declarations {
            let key = &d.operation;
            if key.namespace() != Some(namespace) {
                return Err(Refusal::Namespace);
            }
            if !nonempty(&d.label)
                || !nonempty(&d.meaning)
                || !d.signature.valid()
                || d.accepts
                    .iter()
                    .any(|v| v.major != key.version.major || v >= &key.version)
            {
                return Err(Refusal::Malformed);
            }
            if key.version.major == 0
                || !seen.insert(key)
                || self.entries.get(key).is_some_and(|other| other != d)
            {
                return Err(Refusal::Conflict);
            }
            for predecessor in &d.accepts {
                let k = Reference {
                    id: key.id.clone(),
                    version: *predecessor,
                };
                let prior = self
                    .inspect(&k)
                    .or_else(|| package.declarations.iter().find(|p| p.operation == k));
                if prior.is_some_and(|prior| {
                    prior.signature != d.signature || prior.meaning != d.meaning
                }) {
                    return Err(Refusal::Incompatible);
                }
            }
            if !types(&d.signature) {
                return Err(Refusal::UnknownType);
            }
        }
        self.owners.insert(namespace.into(), publisher.into());
        for d in package.declarations {
            self.entries.insert(d.operation.clone(), d);
        }
        Ok(())
    }

    pub fn declarations(&self) -> impl Iterator<Item = &Declaration> {
        self.entries.values()
    }

    pub fn inspect(&self, key: &Reference) -> Option<&Declaration> {
        self.entries.get(key)
    }

    /// Register an explicit implementation claim after admission. A key change
    /// never silently moves a pin. A generation can only move forward.
    /// # Errors
    /// Rejects unknown declarations, changed contracts and stale generations.
    pub fn implement(&mut self, p: Provider) -> Result<(), Refusal> {
        let d = self.inspect(&p.operation).ok_or(Refusal::Missing)?;
        if p.signature != d.signature || !nonempty(&p.key) {
            return Err(Refusal::Incompatible);
        }
        let key = (p.operation.clone(), p.key.clone());
        if self
            .generations
            .get(&key)
            .is_some_and(|old| *old >= p.generation)
        {
            return Err(Refusal::Conflict);
        }
        self.generations.insert(key.clone(), p.generation);
        self.providers.insert(key, p);
        Ok(())
    }

    pub fn admitted(&self, p: &Provider) -> bool {
        self.providers.get(&(p.operation.clone(), p.key.clone())) == Some(p)
    }

    pub fn remove_provider(&mut self, key: &str) {
        self.providers.retain(|(_, k), _| k != key);
    }
    pub fn withdraw(&mut self, key: &Reference) {
        self.entries.remove(key);
        self.providers.retain(|(op, _), _| op != key);
    }

    fn meaning_id(&self, d: &Declaration) -> [u8; 32] {
        // Called only for entries published into this catalog. A fingerprint
        // detects changed terms. It neither admits nor authenticates anyone.
        let publisher = &self.owners[d.operation.namespace().expect("published namespace")];
        let mut hash = blake3::Hasher::new_derive_key("hest.operation.meaning/v1");
        hash.update(&(publisher.len() as u64).to_le_bytes());
        hash.update(publisher.as_bytes());
        hash.update(d.meaning.as_bytes());
        *hash.finalize().as_bytes()
    }

    /// Call on withdrawal, removal or a change of disclosure policy.
    pub fn redact(&self, saved: &mut Saved, allowed: bool) {
        saved.explanation = self
            .inspect(&saved.operation)
            .filter(|d| {
                allowed
                    && d.retain_label
                    && d.signature == saved.signature
                    && self.meaning_id(d) == saved.meaning_id
            })
            .map(|d| d.label.clone());
    }

    /// # Errors
    /// An unpublished intent cannot become a durable binding.
    pub fn save(
        &self,
        key: &Reference,
        provider: ProviderRule,
        allow_label: bool,
    ) -> Result<Saved, Refusal> {
        let d = self.inspect(key).ok_or(Refusal::Missing)?;
        let mut saved = Saved {
            operation: key.clone(),
            provider,
            signature: d.signature.clone(),
            meaning_id: self.meaning_id(d),
            explanation: None,
        };
        self.redact(&mut saved, allow_label);
        Ok(saved)
    }

    /// Resolve on every activation. The default is selected by the host, never
    /// taken from the persisted reference. The newest *available* compatible
    /// revision wins for that provider. A previously accepted revision is a floor.
    /// # Errors
    /// Rejects missing, forged, incompatible and unavailable bindings.
    pub fn resolve(&self, saved: &Saved, default: &str) -> Result<Resolution, Refusal> {
        let provider = match &saved.provider {
            ProviderRule::Pin(k) => k.as_str(),
            ProviderRule::Follow => default,
        };
        if self.inspect(&saved.operation).is_some_and(|d| {
            d.signature != saved.signature || self.meaning_id(d) != saved.meaning_id
        }) {
            return Err(Refusal::Incompatible);
        }
        let mut error = Refusal::Missing;
        for (key, d) in self
            .entries
            .iter()
            .rev()
            .filter(|(k, _)| k.id == saved.operation.id)
        {
            if key != &saved.operation
                && (!d.accepts.contains(&saved.operation.version)
                    || key.version.major != saved.operation.version.major)
            {
                if error == Refusal::Missing {
                    error = Refusal::Incompatible;
                }
                continue;
            }
            if d.signature != saved.signature || self.meaning_id(d) != saved.meaning_id {
                error = Refusal::Incompatible;
                continue;
            }
            if let Some(p) = self.providers.get(&(key.clone(), provider.into())) {
                return Ok(Resolution {
                    implementation: p.implementation,
                    operation: key.clone(),
                    provider: p.key.clone(),
                    generation: p.generation,
                });
            }
            error = Refusal::Unavailable;
        }
        Err(error)
    }

    /// # Errors
    /// Refuse a changed prompt or provider even if the new one is compatible.
    pub fn recheck(&self, saved: &Saved, default: &str, shown: &Resolution) -> Result<(), Refusal> {
        if self.resolve(saved, default)? != *shown {
            return Err(Refusal::Stale);
        }
        Ok(())
    }
}

impl Saved {
    /// Check a link between two saved workflow operations. Readings can
    /// produce an input but cannot act as commands or consume results.
    pub fn supplies(&self, next: &Self) -> bool {
        let output = match &self.signature.kind {
            Kind::Command { result, .. } => result.as_deref(),
            Kind::Reading { value, .. } => Some(value.as_str()),
        };
        matches!(&next.signature.kind,Kind::Command{input,..} if output==Some(input.as_str()))
    }
}

#[cfg(test)]
mod tests;
