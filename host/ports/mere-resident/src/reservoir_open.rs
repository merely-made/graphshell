// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Open a persona's sealed reservoir catalog under exclusive ownership. A
//! catalog still in plaintext, or one a sealing upgrade left part-way, is
//! refused by name and left as it is (long-runs D88, C-G4); mere data with no
//! catalog at all needs recovery.

use std::fs::{self, OpenOptions};
use std::path::Path;

use catchment::{
    MERES_DIR, RESERVOIR_DB_FILENAME, RESERVOIR_INDEX_SCHEMA, RESERVOIR_INDEX_SLOT,
    open_reservoir_backend, reservoir_dir,
};
use muniment::{Backend, RedbBackend};
use serde::Deserialize;

use crate::reservoir_custody::{Protected, ReservoirCustody};

/// The slot the sealing upgrade kept its phase in while it ran.
const UPGRADE_STATE: &str = "mere/reservoir/sealing-upgrade/v1";
/// A catalog stored in plaintext, before the index was sealed.
pub const PLAINTEXT_CATALOG: &str = "a plaintext catalog, before sealing";
/// A store a sealing upgrade began and did not finish.
pub const UPGRADE_PART_WAY: &str = "a sealing upgrade left part-way";

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// Whether `dir` holds any mere directory.
fn holds_meres(dir: &Path) -> Result<bool, String> {
    match fs::read_dir(dir) {
        Ok(mut entries) => Ok(entries.next().is_some()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(message(error)),
    }
}

/// Hold the owner lock while the index file is checked. After open, the
/// returned backend itself holds the ordinary exclusive reservoir lock.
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
    let raw = open_reservoir_backend(root, keys.persona).map_err(message)?;
    let refused = |form: &str| {
        format!(
            "{} is in an old form this build does not read ({form}); it is left as it is",
            dir.join(RESERVOIR_DB_FILENAME).display()
        )
    };
    let upgrading = seal
        .protect(raw.clone())
        .get(UPGRADE_STATE)
        .await
        .map_err(message)?;
    if upgrading.is_some() {
        return Err(refused(UPGRADE_PART_WAY));
    }
    let index = raw.get(RESERVOIR_INDEX_SLOT).await.map_err(message)?;
    let Some(index) = index else {
        if holds_meres(&dir.join(MERES_DIR))? || !raw.list("").await.map_err(message)?.is_empty() {
            return Err("mere data exists without a reservoir catalog; recovery is required".into());
        }
        return Ok(seal.protect(raw));
    };
    // Sealed envelopes and corrupt bytes go on to the authenticated open.
    #[derive(Deserialize)]
    struct Header {
        schema: String,
    }
    if serde_json::from_slice::<Header>(&index).is_ok_and(|h| h.schema == RESERVOIR_INDEX_SCHEMA) {
        return Err(refused(PLAINTEXT_CATALOG));
    }
    Ok(seal.protect(raw))
}

#[cfg(test)]
#[path = "reservoir_open_tests.rs"]
mod tests;
