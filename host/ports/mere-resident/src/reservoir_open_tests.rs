// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Long-runs D88 (C-G4): the plaintext catalog and a part-way sealing upgrade,
//! once converted on open, are refused by name and left as they are; a sealed
//! catalog opens; mere data with no catalog needs recovery.

use super::*;
use catchment::{DomainId, ReservoirStore, open_mere_backend};
use personae::PersonaId;
use uuid::Uuid;

const SESSION: &str = "sessions/one/changes.jsonl/0000000000000000";
const MARKER: &[u8] = b"unique legacy private music phrase";

fn keys() -> ReservoirCustody {
    ReservoirCustody::fixture(PersonaId::from_uuid(Uuid::new_v4()))
}

/// A plaintext catalog with one mere and its journal, as stores held before
/// the index was sealed.
async fn plaintext(root: &Path, person: PersonaId) {
    let raw = open_reservoir_backend(root, person).unwrap();
    let mut catalog = ReservoirStore::<_, pandect::Author>::open(raw.clone(), person)
        .await
        .unwrap();
    let (mere, _) = catalog
        .ensure(DomainId::new("music").unwrap(), 22)
        .await
        .unwrap();
    open_mere_backend(root, person, mere.id)
        .unwrap()
        .put(SESSION, MARKER)
        .await
        .unwrap();
}

/// Every file under `dir`, with its bytes; a redb file is named alone, since
/// opening one rewrites its header (its records are [`records`]).
fn files(dir: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files(&path));
        } else if path.extension().is_some_and(|e| e == "redb") {
            out.push((path, Vec::new()));
        } else if !path.ends_with(".m3-owner.lock") {
            out.push((path.clone(), fs::read(&path).unwrap()));
        }
    }
    out.sort();
    out
}

/// Every record the catalog file holds, read raw.
async fn records(root: &Path, person: PersonaId) -> Vec<(String, Option<Vec<u8>>)> {
    let raw = open_reservoir_backend(root, person).unwrap();
    let mut out = Vec::new();
    for key in raw.list("").await.unwrap() {
        let value = raw.get(&key).await.unwrap();
        out.push((key, value));
    }
    out
}

fn names(error: &str, root: &Path, keys: &ReservoirCustody, form: &str) {
    let file = reservoir_dir(root, keys.persona).join(RESERVOIR_DB_FILENAME);
    assert_eq!(
        error,
        format!(
            "{} is in an old form this build does not read ({form}); it is left as it is",
            file.display()
        )
    );
}

#[tokio::test]
async fn a_plaintext_catalog_is_refused_by_name_and_left_as_it_is() {
    let tmp = tempfile::tempdir().unwrap();
    let keys = keys();
    plaintext(tmp.path(), keys.persona).await;
    let dir = reservoir_dir(tmp.path(), keys.persona);
    let before = (files(&dir), records(tmp.path(), keys.persona).await);
    let error = open(tmp.path(), &keys).await.err().unwrap();
    names(&error, tmp.path(), &keys, PLAINTEXT_CATALOG);
    assert_eq!((files(&dir), records(tmp.path(), keys.persona).await), before);
}

#[tokio::test]
async fn a_sealing_upgrade_left_part_way_is_refused_by_name() {
    let tmp = tempfile::tempdir().unwrap();
    let keys = keys();
    plaintext(tmp.path(), keys.persona).await;
    let raw = open_reservoir_backend(tmp.path(), keys.persona).unwrap();
    keys.index()
        .protect(raw.clone())
        .put(UPGRADE_STATE, br#"{"preparing":"00000000-0000-0000-0000-000000000001"}"#)
        .await
        .unwrap();
    drop(raw);
    let dir = reservoir_dir(tmp.path(), keys.persona);
    let before = (files(&dir), records(tmp.path(), keys.persona).await);
    assert!(before.1.iter().any(|(key, _)| key == UPGRADE_STATE));
    let error = open(tmp.path(), &keys).await.err().unwrap();
    names(&error, tmp.path(), &keys, UPGRADE_PART_WAY);
    assert_eq!((files(&dir), records(tmp.path(), keys.persona).await), before);
}

/// The control: a catalog written sealed opens, and reopens.
#[tokio::test]
async fn a_sealed_catalog_opens() {
    let tmp = tempfile::tempdir().unwrap();
    let keys = keys();
    let index = open(tmp.path(), &keys).await.unwrap();
    let mut catalog = ReservoirStore::<_, pandect::Author>::open(index, keys.persona)
        .await
        .unwrap();
    let (mere, _) = catalog
        .ensure(DomainId::new("music").unwrap(), 22)
        .await
        .unwrap();
    drop(catalog);
    let index = open(tmp.path(), &keys).await.unwrap();
    let catalog = ReservoirStore::<_, pandect::Author>::open(index, keys.persona)
        .await
        .unwrap();
    assert_eq!(catalog.get_by_id(mere.id).unwrap().created_at_ms, 22);
}

#[tokio::test]
async fn mere_data_without_a_catalog_needs_recovery() {
    let tmp = tempfile::tempdir().unwrap();
    let keys = keys();
    let dir = reservoir_dir(tmp.path(), keys.persona);
    fs::create_dir_all(dir.join(MERES_DIR).join(Uuid::new_v4().to_string())).unwrap();
    let error = open(tmp.path(), &keys).await.err().unwrap();
    assert_eq!(
        error,
        "mere data exists without a reservoir catalog; recovery is required"
    );
}
