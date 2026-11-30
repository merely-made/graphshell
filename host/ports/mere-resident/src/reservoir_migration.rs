// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Upgrade the plaintext catalog and its domain stores under exclusive ownership.
//! Preparation leaves the old stores live. The catalog transaction that installs
//! the sealed index fences old residents before the first directory is moved.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use catchment::{
    MERES_DIR, MereId, RESERVOIR_DB_FILENAME, RESERVOIR_INDEX_SCHEMA, RESERVOIR_INDEX_SLOT,
    RETAINED_DB_FILENAME, ReservoirStore, open_mere_archive_backend, open_mere_backend,
    open_reservoir_backend, reservoir_dir,
};
use muniment::{Backend, RedbBackend, WriteOp};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::reservoir_custody::{Protected, ReservoirCustody};

const STATE: &str = "mere/reservoir/sealing-upgrade/v1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Phase {
    Preparing(Uuid),
    Switching(Uuid),
    Installed(Uuid),
}

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn scratch(dir: &Path, id: Uuid) -> PathBuf {
    dir.join(format!(".m3-upgrade-{id}"))
}

fn exists(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_symlink() => {
            Err(format!("unexpected symbolic link at {}", path.display()))
        },
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(message(error)),
    }
}

fn sync_dir(dir: &Path) -> Result<(), String> {
    #[cfg(unix)]
    File::open(dir)
        .and_then(|file| file.sync_all())
        .map_err(message)?;
    let _ = dir;
    Ok(())
}

fn move_path(source: &Path, target: &Path) -> Result<(), String> {
    fs::rename(source, target)
        .map_err(|e| format!("move {} to {}: {e}", source.display(), target.display()))?;
    sync_dir(target.parent().expect("migration target parent"))?;
    sync_dir(source.parent().expect("migration source parent"))
}

async fn phase(store: &RedbBackend, keys: &ReservoirCustody) -> Result<Option<Phase>, String> {
    keys.index()
        .protect(store.clone())
        .get(STATE)
        .await
        .map_err(message)?
        .map(|bytes| serde_json::from_slice(&bytes).map_err(message))
        .transpose()
}

/// Hold a stable lock across replacement of the redb index file. After open,
/// the returned backend itself holds the ordinary exclusive reservoir lock.
pub(super) async fn open(
    root: &Path,
    keys: &ReservoirCustody,
) -> Result<Protected<RedbBackend>, String> {
    let seal = keys.index();
    seal.gate.writable()?;
    let dir = reservoir_dir(root, keys.persona);
    fs::create_dir_all(&dir).map_err(message)?;
    let owner = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join(".m3-owner.lock"))
        .map_err(message)?;
    owner
        .try_lock()
        .map_err(|e| format!("could not open the reservoir at {}: {e}", dir.display()))?;
    let mut raw = open_reservoir_backend(root, keys.persona).map_err(message)?;
    let state = phase(&raw, keys).await?;
    let switching = match state {
        Some(Phase::Installed(id)) => {
            clean(&dir, id, &raw, keys).await?;
            None
        },
        Some(Phase::Switching(id)) => Some(id),
        preparing => {
            let index = raw.get(RESERVOIR_INDEX_SLOT).await.map_err(message)?;
            // Only the known legacy schema is converted. Corrupt bytes and
            // sealed envelopes continue through normal authenticated open.
            let legacy = index.as_deref().is_some_and(|bytes| {
                #[derive(Deserialize)]
                struct Header {
                    schema: String,
                }
                serde_json::from_slice::<Header>(bytes)
                    .is_ok_and(|header| header.schema == RESERVOIR_INDEX_SCHEMA)
            });
            if index.is_none()
                && (!mere_dirs(&dir.join(MERES_DIR))?.is_empty()
                    || !raw.list("").await.map_err(message)?.is_empty())
            {
                return Err(
                    "mere data exists without a reservoir catalog; recovery is required".into(),
                );
            }
            if legacy {
                let index = index.expect("legacy catalog bytes");
                // Validate ownership before recording even the preparation marker.
                let catalog = ReservoirStore::<_, pandect::Author>::open(raw.clone(), keys.persona)
                    .await
                    .map_err(message)?;
                if catalog.meres().any(|record| record.vault.is_some()) {
                    return Err("legacy plaintext catalog contains a domain vault binding".into());
                }
                let id = match preparing {
                    Some(Phase::Preparing(id)) => id,
                    None => {
                        let id = Uuid::new_v4();
                        if exists(&scratch(&dir, id))? {
                            return Err("migration workspace already exists".into());
                        }
                        seal.protect(raw.clone())
                            .put(
                                STATE,
                                &serde_json::to_vec(&Phase::Preparing(id)).map_err(message)?,
                            )
                            .await
                            .map_err(message)?;
                        id
                    },
                    _ => unreachable!(),
                };
                prepare(root, keys, &raw, &index, id).await?;
                Some(id)
            } else if preparing.is_some() {
                return Err("the legacy catalog changed during sealing preparation".into());
            } else {
                None
            }
        },
    };
    if let Some(id) = switching {
        raw = install(root, keys, raw, id).await?;
    }
    Ok(seal.protect(raw))
}

// Reject filesystem entries the logical directory backend cannot represent,
// before any original is retired. Do not follow links into another store.
fn inspect_files(dir: &Path, target: Option<&Path>, at_root: bool) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(message)? {
        let entry = entry.map_err(message)?;
        let ty = entry.file_type().map_err(message)?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "non-UTF-8 mere filename")?;
        let journal_control = at_root
            && ty.is_file()
            && (name == ".muniment-lock"
                || (target.is_none()
                    && matches!(name.as_str(), ".muniment-redo" | ".muniment-redo.staging")));
        if ty.is_symlink()
            || (!ty.is_file() && !ty.is_dir())
            || (name.starts_with(".muniment") && !journal_control)
        {
            return Err(format!(
                "unsupported legacy store entry: {}",
                entry.path().display()
            ));
        }
        if at_root
            && matches!(name.as_str(), "archive.redb" | RETAINED_DB_FILENAME)
            && !ty.is_file()
        {
            return Err(format!(
                "expected a database file at {}",
                entry.path().display()
            ));
        }
        if let Some(target) = target
            && ty.is_file()
            && name.ends_with(".jsonl")
        {
            let mut file = File::open(entry.path()).map_err(message)?;
            if file.metadata().map_err(message)?.len() > 0 {
                file.seek(SeekFrom::End(-1)).map_err(message)?;
                let mut last = [0; 1];
                file.read_exact(&mut last).map_err(message)?;
                if last[0] != b'\n' {
                    return Err(format!(
                        "incomplete journal entry at {}",
                        entry.path().display()
                    ));
                }
            } else {
                File::create(target.join(&name)).map_err(message)?;
            }
        }
        if ty.is_dir() {
            let child = target.map(|path| path.join(&name));
            if let Some(child) = &child {
                fs::create_dir_all(child).map_err(message)?;
            }
            inspect_files(&entry.path(), child.as_deref(), false)?;
        }
    }
    Ok(())
}

fn sync_tree(dir: &Path) -> Result<(), String> {
    for entry in fs::read_dir(dir).map_err(message)? {
        let entry = entry.map_err(message)?;
        if entry.file_type().map_err(message)?.is_dir() {
            sync_tree(&entry.path())?;
        } else {
            OpenOptions::new()
                .write(true)
                .open(entry.path())
                .and_then(|file| file.sync_all())
                .map_err(message)?;
        }
    }
    sync_dir(dir)
}

async fn copy_values<B: Backend, C: Backend>(
    source: &B,
    target: &C,
    skip: &[&str],
) -> Result<(), String> {
    let mut names = source.list("").await.map_err(message)?;
    names.retain(|key| !skip.contains(&key.as_str()));
    names.sort(); // Directory journal entries must be appended in sequence.
    for key in &names {
        let bytes = source
            .get(key)
            .await
            .map_err(message)?
            .ok_or("legacy slot disappeared")?;
        target.put(key, &bytes).await.map_err(message)?;
        if target.get(key).await.map_err(message)?.as_deref() != Some(&bytes[..]) {
            return Err(format!("sealed copy failed verification for {key}"));
        }
    }
    let mut actual = target.list("").await.map_err(message)?;
    actual.sort();
    if actual != names {
        return Err("sealed copy has a different slot inventory".into());
    }
    Ok(())
}

fn mere_dirs(parent: &Path) -> Result<Vec<(MereId, PathBuf)>, String> {
    let mut dirs = Vec::new();
    if !exists(parent)? {
        return Ok(dirs);
    }
    for entry in fs::read_dir(parent).map_err(message)? {
        let entry = entry.map_err(message)?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "non-UTF-8 mere directory")?;
        let uuid =
            Uuid::parse_str(&name).map_err(|_| format!("unrecognized mere directory {name}"))?;
        if !entry.file_type().map_err(message)?.is_dir() || uuid.to_string() != name {
            return Err(format!("invalid mere directory {name}"));
        }
        dirs.push((MereId(uuid), entry.path()));
    }
    Ok(dirs)
}

async fn prepare(
    root: &Path,
    keys: &ReservoirCustody,
    raw: &RedbBackend,
    index: &[u8],
    id: Uuid,
) -> Result<(), String> {
    let dir = reservoir_dir(root, keys.persona);
    let stage = scratch(&dir, id);
    if exists(&stage.join("original-meres"))? {
        return Err("original stores found in an unfinished preparation".into());
    }
    if exists(&stage)? {
        fs::remove_dir_all(&stage).map_err(message)?;
    }
    let new_dir = reservoir_dir(&stage, keys.persona);
    fs::create_dir_all(new_dir.join(MERES_DIR)).map_err(message)?;
    for (mere, path) in mere_dirs(&dir.join(MERES_DIR))? {
        inspect_files(&path, None, true)?;
        let source = open_mere_backend(root, keys.persona, mere).map_err(message)?;
        let target = keys.open_sessions(&stage, mere)?;
        // Opening recovers any recorded legacy transaction. Now preserve
        // empty directories and logs and check the tail before list indexes it.
        inspect_files(
            &path,
            Some(&catchment::mere_dir(&stage, keys.persona, mere)),
            true,
        )?;
        copy_values(&source, &target, &["archive.redb", RETAINED_DB_FILENAME]).await?;
        if exists(&path.join("archive.redb"))? {
            let archive = open_mere_archive_backend(root, keys.persona, mere).map_err(message)?;
            let target = keys.open_archive(&stage, mere)?;
            copy_values(&archive, &target, &[]).await?;
        }
    }
    let new = open_reservoir_backend(&stage, keys.persona).map_err(message)?;
    let sealed = keys.index().protect(new.clone());
    copy_values(raw, &sealed, &[STATE]).await?;
    sealed
        .put(
            STATE,
            &serde_json::to_vec(&Phase::Installed(id)).map_err(message)?,
        )
        .await
        .map_err(message)?;
    drop((new, sealed));
    // Persist generation directory entries before making the original index
    // unreadable to a plaintext-only resident.
    sync_tree(&new_dir)?;
    let mut directory = new_dir.parent();
    while let Some(path) = directory {
        sync_dir(path)?;
        if path == dir {
            break;
        }
        directory = path.parent();
    }
    keys.index().gate.writable()?;
    keys.index()
        .protect(raw.clone())
        .apply(&[
            WriteOp::Put {
                key: RESERVOIR_INDEX_SLOT.into(),
                value: index.to_vec(),
            },
            WriteOp::Put {
                key: STATE.into(),
                value: serde_json::to_vec(&Phase::Switching(id)).map_err(message)?,
            },
        ])
        .await
        .map_err(message)
}

async fn install(
    root: &Path,
    keys: &ReservoirCustody,
    raw: RedbBackend,
    id: Uuid,
) -> Result<RedbBackend, String> {
    let dir = reservoir_dir(root, keys.persona);
    let stage = scratch(&dir, id);
    let new_dir = reservoir_dir(&stage, keys.persona);
    let candidate = new_dir.join(RESERVOIR_DB_FILENAME);
    if !exists(&candidate)? {
        return Err("verified sealed index is missing".into());
    }
    {
        let new = open_reservoir_backend(&stage, keys.persona).map_err(message)?;
        if phase(&new, keys).await? != Some(Phase::Installed(id))
            || keys
                .index()
                .protect(new.clone())
                .get(RESERVOIR_INDEX_SLOT)
                .await
                .map_err(message)?
                != keys
                    .index()
                    .protect(raw.clone())
                    .get(RESERVOIR_INDEX_SLOT)
                    .await
                    .map_err(message)?
        {
            return Err("sealed index does not match the pending migration".into());
        }
        ReservoirStore::<_, pandect::Author>::open(keys.index().protect(new), keys.persona)
            .await
            .map_err(message)?;
    }
    let current = dir.join(MERES_DIR);
    let next = new_dir.join(MERES_DIR);
    let old = stage.join("original-meres");
    if exists(&next)? {
        if exists(&current)? {
            if exists(&old)? {
                return Err("conflicting mere directories during migration".into());
            }
            move_path(&current, &old)?;
        }
        move_path(&next, &current)?;
    }
    if !exists(&current)? {
        return Err("verified mere directory is missing".into());
    }
    // Retained text already has its own custody scope. Move that database
    // intact, including for personas whose retained-content key is unavailable.
    for (_, path) in mere_dirs(&old)? {
        let target_dir = current.join(path.file_name().expect("mere id"));
        if !target_dir.is_dir() {
            return Err("verified mere directory is incomplete".into());
        }
        let retained = path.join(RETAINED_DB_FILENAME);
        if exists(&retained)? {
            let target = target_dir.join(RETAINED_DB_FILENAME);
            if exists(&target)? {
                return Err("conflicting retained stores during migration".into());
            }
            move_path(&retained, &target)?;
        }
    }
    keys.index().gate.writable()?;
    drop(raw);
    // Both the old, fenced index and this replacement refuse old residents.
    // Replacing the entire redb file retires its obsolete plaintext pages.
    move_path(&candidate, &dir.join(RESERVOIR_DB_FILENAME))?;
    let installed = open_reservoir_backend(root, keys.persona).map_err(message)?;
    clean(&dir, id, &installed, keys).await?;
    Ok(installed)
}

async fn clean(
    dir: &Path,
    id: Uuid,
    store: &RedbBackend,
    keys: &ReservoirCustody,
) -> Result<(), String> {
    if phase(store, keys).await? != Some(Phase::Installed(id)) {
        return Err("sealed catalog not installed".into());
    }
    ReservoirStore::<_, pandect::Author>::open(keys.index().protect(store.clone()), keys.persona)
        .await
        .map_err(message)?;
    let stage = scratch(dir, id);
    if exists(&stage)? {
        fs::remove_dir_all(&stage).map_err(message)?;
        sync_dir(dir)?;
    }
    keys.index()
        .protect(store.clone())
        .delete(STATE)
        .await
        .map_err(message)
}

#[cfg(test)]
#[path = "reservoir_migration_tests.rs"]
mod tests;
