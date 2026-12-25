use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use ::registry::diagnostics::{
    DiagnosticEvent, DiagnosticSender, EmissionLoss, EmissionRejection, EmitOutcome,
};

use super::free_fns::{LuaPackRuntime, NativeModRuntime, WasmModRuntime};
use super::lua_pack::AdmittedPack;
use super::types::*;

mod lua_lifecycle;
mod registry_default;
mod registry_impl;

pub struct ModRegistry {
    manifests: HashMap<String, ModManifest>,
    status: HashMap<String, ModStatus>,
    load_order: Vec<String>,
    wasm_sources: HashMap<String, WasmModSource>,
    disabled_mod_ids: HashSet<String>,
    extension_records: HashMap<String, Vec<ModExtensionRecord>>,
    wasm_runtime: Option<std::sync::Arc<dyn WasmModRuntime>>,
    native_runtime: Option<std::sync::Arc<dyn NativeModRuntime>>,
    lua_runtime: Option<std::sync::Arc<dyn LuaPackRuntime>>,
    lua_packs: HashMap<String, AdmittedPack>,
    diagnostics: LoaderDiagnostics,
}

#[derive(Default)]
struct LoaderDiagnostics {
    sender: Option<DiagnosticSender>,
    loss: EmissionLoss,
}

impl LoaderDiagnostics {
    fn message(&mut self, channel_id: &'static str, byte_len: usize) {
        let reason = match &self.sender {
            Some(sender) => {
                match sender.try_send(DiagnosticEvent::MessageSent {
                    channel_id,
                    byte_len,
                }) {
                    EmitOutcome::Accepted { .. } => return,
                    EmitOutcome::Rejected { reason, .. } => reason,
                }
            },
            None => EmissionRejection::NoSink,
        };
        self.loss.record(reason);
    }
}

static ACTIVE_CAPABILITIES: OnceLock<HashSet<String>> = OnceLock::new();

fn parse_disabled_mod_ids_from_env() -> HashSet<String> {
    let mut disabled = HashSet::new();
    if let Ok(raw) = std::env::var("GRAPHSHELL_DISABLE_MODS") {
        for entry in raw.split([',', ';']) {
            let trimmed = entry.trim();
            if !trimmed.is_empty() {
                disabled.insert(trimmed.to_string());
            }
        }
    }
    if std::env::var("GRAPHSHELL_DISABLE_VERSO")
        .map(|value| {
            let normalized = value.trim().to_ascii_lowercase();
            normalized == "1" || normalized == "true" || normalized == "yes"
        })
        .unwrap_or(false)
    {
        disabled.insert("mod:web-runtime".to_string());
    }
    disabled
}

pub(crate) fn compute_active_capabilities() -> HashSet<String> {
    let mut registry = ModRegistry::new();
    let _ = registry.resolve_dependencies();
    let _ = registry.load_all();
    registry.active_capability_ids()
}

#[cfg(test)]
pub fn compute_active_capabilities_with_disabled(disabled: &HashSet<String>) -> HashSet<String> {
    let mut registry = ModRegistry::new_with_disabled(disabled);
    let _ = registry.resolve_dependencies();
    let _ = registry.load_all();
    registry.active_capability_ids()
}

pub fn runtime_has_capability(capability_id: &str) -> bool {
    ACTIVE_CAPABILITIES
        .get_or_init(compute_active_capabilities)
        .contains(capability_id)
}
