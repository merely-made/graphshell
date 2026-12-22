use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use proofs::Hash;
use serde::{Deserialize, Serialize};

use super::free_fns::component_preamble_ok;
use super::lua_pack::AdmissionLevel;
use super::types::{ModCapability, ModManifest};
use crate::{OriginRefusal, validate_origin};

/// The component's checksum, `sha256:<hex>`: the form registries and `wkg.lock` use.
pub fn hash_bytes(bytes: &[u8]) -> String {
    Hash::sha256(bytes).to_oci()
}

/// Rehash under the function the record names, so a BLAKE3 record still verifies.
fn check_recorded(recorded: &str, bytes: &[u8]) -> Result<(), String> {
    match Hash::parse(recorded) {
        Ok(hash) if hash.matches(bytes) => Ok(()),
        Ok(hash) => Err(Hash::digest(hash.func(), bytes).to_oci()),
        Err(_) => Err(hash_bytes(bytes)),
    }
}

pub fn capability_name(capability: ModCapability) -> &'static str {
    match capability {
        ModCapability::Network => "network",
        ModCapability::Filesystem => "filesystem",
        ModCapability::Identity => "identity",
        ModCapability::Clipboard => "clipboard",
        ModCapability::Exec => "exec",
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordEvent {
    pub at_unix: u64,
    pub note: String,
}

impl RecordEvent {
    pub fn now(note: impl Into<String>) -> Self {
        Self {
            at_unix: now_unix(),
            note: note.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstallRecord {
    pub id: String,
    pub version: String,
    pub level: AdmissionLevel,
    pub source_hash: String,
    pub build_hash: Option<String>,
    pub declared: Vec<String>,
    pub granted: Vec<String>,
    pub provided: Vec<String>,
    pub last_check: Option<RecordEvent>,
    pub last_build: Option<RecordEvent>,
    pub last_trap: Option<RecordEvent>,
}

impl InstallRecord {
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn from_json(text: &str) -> Result<Self, String> {
        serde_json::from_str(text).map_err(|e| e.to_string())
    }

    pub fn verify_component(&self, bytes: &[u8]) -> Result<(), WasmRefusal> {
        if self.level == AdmissionLevel::DevMode {
            return Ok(());
        }
        check_recorded(&self.source_hash, bytes).map_err(|found| WasmRefusal::ComponentChanged {
            id: self.id.clone(),
            pinned: self.source_hash.clone(),
            found,
        })
    }

    pub fn verify_cwasm(&self, bytes: &[u8]) -> Result<(), WasmRefusal> {
        let checked = match (&self.level, &self.build_hash) {
            (AdmissionLevel::Conformant, Some(recorded)) => check_recorded(recorded, bytes),
            _ => Err(hash_bytes(bytes)),
        };
        checked.map_err(|found| WasmRefusal::ForeignCwasm {
            id: self.id.clone(),
            recorded: self.build_hash.clone(),
            found,
        })
    }

    pub fn note_trap(&mut self, why: impl Into<String>) {
        self.last_trap = Some(RecordEvent::now(why));
    }

    pub fn note_check(&mut self, outcome: impl Into<String>) {
        self.last_check = Some(RecordEvent::now(outcome));
    }

    pub fn note_component_build(&mut self, outcome: impl Into<String>) {
        self.last_build = Some(RecordEvent::now(outcome));
    }

    pub fn note_build(&mut self, build_hash: String) {
        self.last_build = Some(RecordEvent::now(build_hash.clone()));
        self.build_hash = Some(build_hash);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WasmRefusal {
    Unreadable {
        path: String,
        why: String,
    },
    NotAComponent {
        path: String,
    },
    ComponentChanged {
        id: String,
        pinned: String,
        found: String,
    },
    ForeignCwasm {
        id: String,
        recorded: Option<String>,
        found: String,
    },
    NoRecord {
        id: String,
    },
    BadOrigin {
        id: String,
        refusal: OriginRefusal,
    },
}

impl WasmRefusal {
    pub fn words(&self) -> String {
        match self {
            Self::Unreadable { path, why } => format!("{path} could not be read: {why}"),
            Self::NotAComponent { path } => format!("{path} is not a Wasm component"),
            Self::ComponentChanged { id, pinned, found } => format!(
                "component of '{id}' changed since admission (pinned {pinned}, found {found}); re-admit it"
            ),
            Self::ForeignCwasm {
                id,
                recorded,
                found,
            } => format!(
                "cwasm for '{id}' was not built by this host (hash {found}, recorded {})",
                recorded.as_deref().unwrap_or("none")
            ),
            Self::NoRecord { id } => format!("no install record for '{id}'; a cwasm needs one"),
            Self::BadOrigin { id, refusal } => format!("'{id}': {}", refusal.words()),
        }
    }
}

impl std::fmt::Display for WasmRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.words())
    }
}

impl std::error::Error for WasmRefusal {}

pub fn admit_wasm(
    manifest: &ModManifest,
    version: &str,
    component: &Path,
    level: AdmissionLevel,
    allowed: &[ModCapability],
    prior: Option<&InstallRecord>,
) -> Result<InstallRecord, WasmRefusal> {
    for origin in &manifest.document_script_origins {
        validate_origin(origin).map_err(|refusal| WasmRefusal::BadOrigin {
            id: manifest.mod_id.clone(),
            refusal,
        })?;
    }
    let bytes = std::fs::read(component).map_err(|e| WasmRefusal::Unreadable {
        path: component.display().to_string(),
        why: e.to_string(),
    })?;
    if !component_preamble_ok(&bytes) {
        return Err(WasmRefusal::NotAComponent {
            path: component.display().to_string(),
        });
    }
    let hash = hash_bytes(&bytes);
    let mut kept_build = None;
    if let Some(p) = prior {
        if level == AdmissionLevel::Conformant && p.level == AdmissionLevel::Conformant {
            p.verify_component(&bytes)?;
            kept_build = p.build_hash.clone();
        }
    }
    let names = |caps: Vec<ModCapability>| -> Vec<String> {
        caps.into_iter()
            .map(|c| capability_name(c).to_string())
            .collect()
    };
    let declared = names(manifest.capabilities.clone());
    let granted = match level {
        AdmissionLevel::Conformant => names(
            manifest
                .capabilities
                .iter()
                .copied()
                .filter(|c| allowed.contains(c))
                .collect(),
        ),
        AdmissionLevel::DevMode => Vec::new(),
    };
    let mut provided = manifest.provides.clone();
    provided.extend(
        manifest
            .document_script_origins
            .iter()
            .map(|o| format!("document-script:{o}")),
    );
    Ok(InstallRecord {
        id: manifest.mod_id.clone(),
        version: version.to_string(),
        level,
        source_hash: hash,
        build_hash: kept_build,
        declared,
        granted,
        provided,
        last_check: Some(RecordEvent::now("admitted")),
        last_build: None,
        last_trap: None,
    })
}
