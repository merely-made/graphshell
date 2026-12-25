use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use proofs::Hash;
use serde::{Deserialize, Serialize};

use super::contributes::Contribution;
use super::pack_content::PackContent;
use super::types::{Grants, ModManifest, ModType};

pub const LUA_PACK_MANIFEST: &str = "mod.toml";

pub const LUA_PACK_ABI: u32 = 1;

const TOP_KEYS: &[&str] = &[
    "abi",
    "mod_id",
    "display_name",
    "mod_type",
    "files",
    "grants",
    "contributes",
];
const GRANT_KEYS: &[&str] = &["classes", "commands"];
const COMMAND_KEYS: &[&str] = &["kind", "id", "label", "effect", "source", "targets"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdmissionLevel {
    Conformant,
    DevMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackRefusal {
    NoManifest {
        root: String,
    },
    Unreadable {
        path: String,
        why: String,
    },
    MalformedSchema {
        path: String,
        why: String,
    },
    UnknownField {
        key: String,
    },
    NotLuaPack {
        found: String,
    },
    UnknownAbi {
        found: u32,
        supported: u32,
    },
    ForeignContribution {
        id: String,
    },
    UnqualifiedId {
        id: String,
        expected_prefix: String,
    },
    DuplicateId {
        id: String,
    },
    PathEscape {
        declared: String,
    },
    NotLuaSource {
        path: String,
    },
    UndeclaredFile {
        path: String,
    },
    EmptyPack {
        root: String,
    },
    DuplicateModId {
        mod_id: String,
    },
    PackChanged {
        pinned: String,
        found: String,
    },
}

impl PackRefusal {
    pub fn words(&self) -> String {
        match self {
            Self::NoManifest { root } => format!("no {LUA_PACK_MANIFEST} in {root}"),
            Self::Unreadable { path, why } => format!("{path} could not be read: {why}"),
            Self::MalformedSchema { path, why } => format!("{path} is malformed: {why}"),
            Self::UnknownField { key } => format!("the manifest has an unknown key: {key}"),
            Self::NotLuaPack { found } => {
                format!("mod_type is \"{found}\", and a command pack is \"lua\"")
            },
            Self::UnknownAbi { found, supported } => {
                format!("pack format {found}, and this build reads {supported}")
            },
            Self::ForeignContribution { id } => {
                format!("{id} is not a command, and a pack contributes commands only")
            },
            Self::UnqualifiedId {
                id,
                expected_prefix,
            } => format!("{id} is not qualified by its pack: expected {expected_prefix}<name>"),
            Self::DuplicateId { id } => format!("two commands claim {id}"),
            Self::PathEscape { declared } => format!("{declared} leaves the pack root"),
            Self::NotLuaSource { path } => format!("{path} is not a .lua file"),
            Self::UndeclaredFile { path } => {
                format!("{path} is in the pack and the manifest does not declare it")
            },
            Self::EmptyPack { root } => format!("{root} declares no commands"),
            Self::DuplicateModId { mod_id } => format!("a mod with id {mod_id} is already known"),
            Self::PackChanged { pinned, found } => {
                format!("its files changed since it was admitted: {pinned} is now {found}")
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedPack {
    pub manifest: ModManifest,
    pub root: PathBuf,
    pub level: AdmissionLevel,
    pub diagnostics: Vec<PackRefusal>,
    pub sources: BTreeMap<String, String>,
    pub content: PackContent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackLifecycleError {
    Refused(PackRefusal),
    NoRuntime,
    UnknownPack(String),
    IdChanged { was: String, now: String },
    Activation { mod_id: String, reason: String },
    Unload(super::types::ModUnloadError),
}

impl std::fmt::Display for PackLifecycleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(refusal) => write!(f, "not admitted: {}", refusal.words()),
            Self::NoRuntime => write!(f, "no LuaPackRuntime injected"),
            Self::UnknownPack(id) => write!(f, "no lua pack {id}"),
            Self::IdChanged { was, now } => {
                write!(f, "pack {was} now declares mod_id {now}")
            },
            Self::Activation { mod_id, reason } => write!(f, "pack {mod_id}: {reason}"),
            Self::Unload(error) => write!(f, "unload failed: {error:?}"),
        }
    }
}

impl std::error::Error for PackLifecycleError {}

#[derive(Debug, Deserialize)]
struct RawPack {
    abi: u32,
    mod_id: String,
    display_name: Option<String>,
    mod_type: String,
    #[serde(default)]
    files: Vec<String>,
    #[serde(default)]
    grants: Grants,
    #[serde(default)]
    contributes: Vec<Contribution>,
}

/// Admit only the pack that was admitted before. Dev mode follows the files.
pub fn admit_pinned(
    root: &Path,
    level: AdmissionLevel,
    pin: Option<&Hash>,
) -> Result<AdmittedPack, PackRefusal> {
    let pack = admit(root, level)?;
    match pin {
        Some(pin) if level == AdmissionLevel::Conformant && *pin != pack.content.digest() => {
            Err(PackRefusal::PackChanged {
                pinned: pin.to_oci(),
                found: pack.content.digest().to_oci(),
            })
        },
        _ => Ok(pack),
    }
}

pub fn admit(root: &Path, level: AdmissionLevel) -> Result<AdmittedPack, PackRefusal> {
    let manifest_path = root.join(LUA_PACK_MANIFEST);
    if !manifest_path.is_file() {
        return Err(PackRefusal::NoManifest {
            root: root.display().to_string(),
        });
    }
    let text =
        std::fs::read_to_string(&manifest_path).map_err(|error| PackRefusal::Unreadable {
            path: LUA_PACK_MANIFEST.to_string(),
            why: error.to_string(),
        })?;
    let value: toml::Value =
        toml::from_str(&text).map_err(|error| PackRefusal::MalformedSchema {
            path: LUA_PACK_MANIFEST.to_string(),
            why: error.to_string(),
        })?;
    let mut found: Vec<PackRefusal> = unknown_keys(&value)
        .into_iter()
        .map(|key| PackRefusal::UnknownField { key })
        .collect();
    let raw: RawPack =
        value
            .try_into()
            .map_err(|error: toml::de::Error| PackRefusal::MalformedSchema {
                path: LUA_PACK_MANIFEST.to_string(),
                why: error.to_string(),
            })?;

    if raw.mod_type != "lua" {
        found.push(PackRefusal::NotLuaPack {
            found: raw.mod_type.clone(),
        });
    }
    if raw.abi != LUA_PACK_ABI {
        found.push(PackRefusal::UnknownAbi {
            found: raw.abi,
            supported: LUA_PACK_ABI,
        });
    }

    let mut declared: BTreeSet<PathBuf> = BTreeSet::new();
    let loaded = check_commands(root, &raw, &mut declared, &mut found);
    for relative in &raw.files {
        match declared_file(root, relative) {
            Ok(path) => {
                declared.insert(canonical(&path));
            },
            Err(refusal) => found.push(refusal),
        }
    }
    found.extend(undeclared(root, &declared));
    if raw.contributes.is_empty() {
        found.push(PackRefusal::EmptyPack {
            root: root.display().to_string(),
        });
    }

    // Read once: the text that runs and the digest that names it are the same bytes.
    let mut files = BTreeMap::from([(LUA_PACK_MANIFEST.to_string(), text.into_bytes())]);
    for relative in loaded.iter().filter_map(source_of).chain(raw.files.iter()) {
        let Ok(path) = declared_file(root, relative) else {
            continue;
        };
        match std::fs::read(&path) {
            Ok(bytes) => {
                files.insert(portable(Path::new(relative)), bytes);
            },
            Err(error) => found.push(PackRefusal::Unreadable {
                path: relative.clone(),
                why: error.to_string(),
            }),
        }
    }

    let mut sources = BTreeMap::new();
    if level == AdmissionLevel::Conformant {
        for source in loaded.iter().filter_map(source_of) {
            let Some(bytes) = files.get(&portable(Path::new(source))) else {
                continue;
            };
            match std::str::from_utf8(bytes) {
                Ok(text) => {
                    sources.insert(source.clone(), text.to_owned());
                },
                Err(error) => found.push(PackRefusal::Unreadable {
                    path: source.clone(),
                    why: error.to_string(),
                }),
            }
        }
    }

    let diagnostics = match level {
        AdmissionLevel::Conformant => {
            if let Some(first) = found.into_iter().next() {
                return Err(first);
            }
            Vec::new()
        },
        AdmissionLevel::DevMode => found,
    };
    let display_name = raw.display_name.unwrap_or_else(|| raw.mod_id.clone());
    let mut manifest = ModManifest::new(
        raw.mod_id,
        display_name,
        ModType::Lua,
        Vec::new(),
        Vec::new(),
        Vec::new(),
    )
    .with_contributes(loaded);
    manifest.grants = raw.grants;
    Ok(AdmittedPack {
        manifest,
        root: root.to_path_buf(),
        level,
        diagnostics,
        sources,
        content: PackContent::new(files),
    })
}

fn source_of(contribution: &Contribution) -> Option<&String> {
    match contribution {
        Contribution::Command { source, .. } => Some(source),
        _ => None,
    }
}

fn check_commands(
    root: &Path,
    raw: &RawPack,
    declared: &mut BTreeSet<PathBuf>,
    found: &mut Vec<PackRefusal>,
) -> Vec<Contribution> {
    let prefix = format!("{}:", raw.mod_id);
    let mut loaded: Vec<Contribution> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for contribution in &raw.contributes {
        let Contribution::Command { id, source, .. } = contribution else {
            found.push(PackRefusal::ForeignContribution {
                id: contribution.id().to_string(),
            });
            continue;
        };
        let mut usable = true;
        if id.strip_prefix(&prefix).is_none_or(str::is_empty) {
            found.push(PackRefusal::UnqualifiedId {
                id: id.clone(),
                expected_prefix: prefix.clone(),
            });
        }
        if !seen.insert(id.clone()) {
            found.push(PackRefusal::DuplicateId { id: id.clone() });
            usable = false;
        }
        match declared_file(root, source) {
            Ok(path) => {
                declared.insert(canonical(&path));
                if !has_extension(&path, "lua") {
                    found.push(PackRefusal::NotLuaSource {
                        path: source.clone(),
                    });
                }
            },
            Err(refusal) => {
                found.push(refusal);
                usable = false;
            },
        }
        if usable {
            loaded.push(contribution.clone());
        }
    }
    loaded
}

fn unknown_keys(value: &toml::Value) -> Vec<String> {
    let mut unknown = Vec::new();
    let Some(top) = value.as_table() else {
        return unknown;
    };
    let strays = |table: &toml::map::Map<String, toml::Value>, known: &[&str], at: &str| {
        let mut keys: Vec<String> = table
            .keys()
            .filter(|key| !known.contains(&key.as_str()))
            .map(|key| {
                if at.is_empty() {
                    key.clone()
                } else {
                    format!("{at}.{key}")
                }
            })
            .collect();
        keys.sort();
        keys
    };
    unknown.extend(strays(top, TOP_KEYS, ""));
    if let Some(grants) = top.get("grants").and_then(toml::Value::as_table) {
        unknown.extend(strays(grants, GRANT_KEYS, "grants"));
    }
    let entries = top.get("contributes").and_then(toml::Value::as_array);
    for (index, entry) in entries.into_iter().flatten().enumerate() {
        let Some(table) = entry.as_table() else {
            continue;
        };
        if table.get("kind").and_then(toml::Value::as_str) == Some("command") {
            unknown.extend(strays(
                table,
                COMMAND_KEYS,
                &format!("contributes[{index}]"),
            ));
        }
    }
    unknown
}

fn declared_file(root: &Path, declared: &str) -> Result<PathBuf, PackRefusal> {
    let path = inside(root, declared)?;
    match std::fs::metadata(&path) {
        Ok(meta) if meta.is_file() => Ok(path),
        Ok(_) => Err(PackRefusal::Unreadable {
            path: declared.to_string(),
            why: "not a file".to_string(),
        }),
        Err(error) => Err(PackRefusal::Unreadable {
            path: declared.to_string(),
            why: error.to_string(),
        }),
    }
}

fn inside(root: &Path, declared: &str) -> Result<PathBuf, PackRefusal> {
    let escape = || PackRefusal::PathEscape {
        declared: declared.to_string(),
    };
    let relative = Path::new(declared);
    let mut normal = false;
    for component in relative.components() {
        match component {
            Component::Normal(_) => normal = true,
            Component::CurDir => {},
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(escape());
            },
        }
    }
    if !normal {
        return Err(escape());
    }
    let joined = root.join(relative);
    match (joined.canonicalize(), root.canonicalize()) {
        (Ok(resolved), Ok(base)) if !resolved.starts_with(&base) => Err(escape()),
        _ => Ok(joined),
    }
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn has_extension(path: &Path, wanted: &str) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(wanted))
}

fn undeclared(root: &Path, declared: &BTreeSet<PathBuf>) -> Vec<PackRefusal> {
    let mut files = Vec::new();
    walk(root, &mut files);
    let manifest = canonical(&root.join(LUA_PACK_MANIFEST));
    let mut stray: Vec<String> = files
        .into_iter()
        .filter(|path| {
            let resolved = canonical(path);
            resolved != manifest && !declared.contains(&resolved)
        })
        .map(|path| portable(path.strip_prefix(root).unwrap_or(&path)))
        .collect();
    stray.sort();
    stray
        .into_iter()
        .map(|path| PackRefusal::UndeclaredFile { path })
        .collect()
}

fn walk(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, found);
        } else if has_extension(&path, "lua") || has_extension(&path, "toml") {
            found.push(path);
        }
    }
}

/// `./lib/a.lua` and `lib/a.lua` are one file, so they get one name.
pub fn portable(path: &Path) -> String {
    path.components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}
