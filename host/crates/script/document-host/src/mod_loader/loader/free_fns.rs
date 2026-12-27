use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use super::contributes::Contribution;
use super::lua_pack::AdmittedPack;
use super::types::*;

#[derive(Debug, Clone, serde::Deserialize)]
struct DiskModManifest {
    mod_id: String,
    display_name: Option<String>,
    #[serde(default)]
    provides: Vec<String>,
    #[serde(default)]
    requires: Vec<String>,
    #[serde(default)]
    contributes: Vec<Contribution>,
    #[serde(default)]
    capabilities: Vec<String>,
    #[serde(default)]
    document_script_origins: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct NativeModRegistration {
    pub manifest: fn() -> ModManifest,
}

inventory::collect!(NativeModRegistration);

pub fn discover_native_mods() -> Vec<ModManifest> {
    inventory::iter::<NativeModRegistration>
        .into_iter()
        .map(|registration| (registration.manifest)())
        .collect()
}

pub fn discover_mod_manifests(
    additional_manifests: impl IntoIterator<Item = ModManifest>,
) -> Vec<ModManifest> {
    let mut manifests = discover_native_mods();
    manifests.extend(additional_manifests);
    manifests
}

fn parse_mod_capability(raw: &str) -> Result<ModCapability, ModLoadPathError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "network" => Ok(ModCapability::Network),
        "filesystem" | "fs" => Ok(ModCapability::Filesystem),
        "identity" => Ok(ModCapability::Identity),
        "clipboard" => Ok(ModCapability::Clipboard),
        "exec" => Ok(ModCapability::Exec),
        other => Err(ModLoadPathError::InvalidCapability {
            capability: other.to_string(),
        }),
    }
}

fn candidate_manifest_paths(path: &Path) -> Vec<PathBuf> {
    let mut candidates = vec![path.with_extension("wasm.toml")];
    if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
        candidates.push(path.with_file_name(format!("{stem}.mod.toml")));
    }
    candidates
}

pub(super) fn component_preamble_ok(bytes: &[u8]) -> bool {
    bytes.len() >= 8
        && bytes[..4] == [0x00, 0x61, 0x73, 0x6d]
        && bytes[4..8] == [0x0d, 0x00, 0x01, 0x00]
}

fn validate_wasm_binary(path: &Path) -> Result<(), ModLoadPathError> {
    let bytes = std::fs::read(path).map_err(|error| ModLoadPathError::Io {
        path: path.to_path_buf(),
        reason: error.to_string(),
    })?;
    if !component_preamble_ok(&bytes) {
        return Err(ModLoadPathError::InvalidWasmBinary(path.to_path_buf()));
    }
    Ok(())
}

pub(super) fn read_wasm_mod_from_path(
    path: &Path,
) -> Result<(ModManifest, WasmModSource), ModLoadPathError> {
    if path.extension().and_then(|ext| ext.to_str()) != Some("wasm") {
        return Err(ModLoadPathError::UnsupportedModPath(path.to_path_buf()));
    }

    validate_wasm_binary(path)?;

    let manifest_path = candidate_manifest_paths(path)
        .into_iter()
        .find(|candidate| candidate.exists())
        .ok_or_else(|| ModLoadPathError::MissingManifest(path.to_path_buf()))?;
    let manifest_raw =
        std::fs::read_to_string(&manifest_path).map_err(|error| ModLoadPathError::Io {
            path: manifest_path.clone(),
            reason: error.to_string(),
        })?;
    let disk_manifest: DiskModManifest =
        toml::from_str(&manifest_raw).map_err(|error| ModLoadPathError::InvalidManifest {
            path: manifest_path.clone(),
            reason: error.to_string(),
        })?;

    let capabilities = disk_manifest
        .capabilities
        .iter()
        .map(|entry| parse_mod_capability(entry))
        .collect::<Result<Vec<_>, _>>()?;
    let mod_id = disk_manifest.mod_id;
    let display_name = disk_manifest.display_name.unwrap_or_else(|| mod_id.clone());

    let mut manifest = ModManifest::new(
        mod_id,
        display_name,
        ModType::Wasm,
        disk_manifest.provides,
        disk_manifest.requires,
        capabilities,
    );
    manifest.contributes = disk_manifest.contributes;
    manifest.document_script_origins = disk_manifest.document_script_origins;

    Ok((
        manifest,
        WasmModSource {
            module_path: path.to_path_buf(),
            manifest_path,
        },
    ))
}

pub fn discover_wasm_mods_in_dir(dir: &Path) -> Vec<(ModManifest, WasmModSource)> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return Vec::new(),
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("wasm") {
            continue;
        }
        if let Ok(pair) = read_wasm_mod_from_path(&path) {
            found.push(pair);
        }
    }
    found
}

pub fn resolve_mod_load_order(
    manifests: &[ModManifest],
) -> Result<Vec<ModManifest>, ModDependencyError> {
    let mut id_to_manifest = HashMap::<String, ModManifest>::new();
    let mut provided_by = HashMap::<String, String>::new();

    for manifest in manifests {
        if id_to_manifest
            .insert(manifest.mod_id.clone(), manifest.clone())
            .is_some()
        {
            return Err(ModDependencyError::DuplicateModId(manifest.mod_id.clone()));
        }
        for provided in &manifest.provides {
            provided_by
                .entry(provided.clone())
                .or_insert_with(|| manifest.mod_id.clone());
        }
    }

    let mut indegree = HashMap::<String, usize>::new();
    let mut edges = HashMap::<String, HashSet<String>>::new();
    for id in id_to_manifest.keys() {
        indegree.insert(id.clone(), 0);
        edges.insert(id.clone(), HashSet::new());
    }

    for manifest in manifests {
        for requirement in &manifest.requires {
            let dependency_mod = provided_by.get(requirement).ok_or_else(|| {
                ModDependencyError::MissingRequirement {
                    mod_id: manifest.mod_id.clone(),
                    requirement: requirement.clone(),
                }
            })?;

            if dependency_mod == &manifest.mod_id {
                continue;
            }

            let deps = edges
                .get_mut(dependency_mod)
                .expect("dependency mod must exist");
            if deps.insert(manifest.mod_id.clone()) {
                *indegree
                    .get_mut(&manifest.mod_id)
                    .expect("mod indegree entry must exist") += 1;
            }
        }
    }

    let mut queue = VecDeque::new();
    for (id, degree) in &indegree {
        if *degree == 0 {
            queue.push_back(id.clone());
        }
    }

    let mut ordered = Vec::new();
    while let Some(id) = queue.pop_front() {
        let manifest = id_to_manifest
            .get(&id)
            .expect("mod id in queue must exist")
            .clone();
        ordered.push(manifest);

        if let Some(dependents) = edges.get(&id) {
            for dependent in dependents {
                let degree = indegree
                    .get_mut(dependent)
                    .expect("dependent indegree entry must exist");
                *degree = degree.saturating_sub(1);
                if *degree == 0 {
                    queue.push_back(dependent.clone());
                }
            }
        }
    }

    if ordered.len() != manifests.len() {
        let unresolved = indegree
            .into_iter()
            .filter_map(|(id, degree)| if degree > 0 { Some(id) } else { None })
            .collect::<Vec<_>>();
        return Err(ModDependencyError::DependencyCycle(unresolved));
    }

    Ok(ordered)
}

pub trait WasmModRuntime: Send + Sync {
    fn activate(&self, manifest: &ModManifest, source: &WasmModSource) -> Result<(), String>;
    fn deactivate(&self, mod_id: &str) -> Result<(), String>;
}

pub trait NativeModRuntime: Send + Sync {
    fn activate(&self, mod_id: &str) -> Result<(), String>;
}

pub trait LuaPackRuntime: Send + Sync {
    fn activate(&self, pack: &AdmittedPack) -> Result<Vec<String>, String>;
    fn unregister(&self, command_id: &str) -> Result<(), String>;
    fn replace(&self, old: &AdmittedPack, new: &AdmittedPack) -> Result<Vec<String>, String> {
        for contribution in &old.manifest.contributes {
            if let super::contributes::Contribution::Command { id, .. } = contribution {
                self.unregister(id)?;
            }
        }
        self.activate(new).inspect_err(|_| {
            let _ = self.activate(old);
        })
    }
}
