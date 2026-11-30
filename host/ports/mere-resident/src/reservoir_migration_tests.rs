// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::*;
use catchment::{DomainId, MereApplicationAccess, open_mere_retained_backend};
use personae::PersonaId;

const SESSION: &str = "sessions/one/changes.jsonl/0000000000000000";
const MARKER: &[u8] = b"unique legacy private music phrase";

fn retained_fixture(
    root: &Path,
    person: PersonaId,
    mere: MereId,
) -> catchment::SealedValues<RedbBackend> {
    let sealer = sporran::WalletEpochSealer::from_epoch(
        person,
        sporran::wallet_store::KeyEpochId(Uuid::nil()),
        b"separate retained store fixture",
    );
    catchment::SealedValues::new(
        open_mere_retained_backend(root, person, mere).unwrap(),
        std::sync::Arc::new(sealer),
    )
}

async fn seed(root: &Path, person: PersonaId) -> (MereId, RedbBackend) {
    let raw = open_reservoir_backend(root, person).unwrap();
    let mut catalog = ReservoirStore::<_, pandect::Author>::open(raw.clone(), person)
        .await
        .unwrap();
    let (mere, _) = catalog
        .ensure(DomainId::new("music").unwrap(), 22)
        .await
        .unwrap();
    catalog
        .set_application_access(
            mere.id,
            "woodshed".into(),
            MereApplicationAccess {
                denied: false,
                ambient: false,
                recorded_at_ms: 123,
                author: pandect::Author::person("fixture"),
            },
        )
        .await
        .unwrap();
    raw.put("extra-index-slot", MARKER).await.unwrap();
    let sessions = open_mere_backend(root, person, mere.id).unwrap();
    sessions.put(SESSION, MARKER).await.unwrap();
    let archive = open_mere_archive_backend(root, person, mere.id).unwrap();
    archive.put("take:1", MARKER).await.unwrap();
    // The retained database has its own, independent custody format.
    let retained = retained_fixture(root, person, mere.id);
    retained.put("opaque", MARKER).await.unwrap();
    (mere.id, raw)
}

async fn verified(root: &Path, keys: &ReservoirCustody, mere: MereId) {
    let index = open(root, keys).await.unwrap();
    assert_eq!(
        index.get("extra-index-slot").await.unwrap().unwrap(),
        MARKER
    );
    let catalog = ReservoirStore::<_, pandect::Author>::open(index, keys.persona)
        .await
        .unwrap();
    assert_eq!(catalog.get_by_id(mere).unwrap().created_at_ms, 22);
    assert_eq!(
        catalog
            .application_access(mere, "woodshed")
            .unwrap()
            .recorded_at_ms,
        123
    );
    assert_eq!(
        keys.open_sessions(root, mere)
            .unwrap()
            .get(SESSION)
            .await
            .unwrap()
            .unwrap(),
        MARKER
    );
    assert_eq!(
        keys.open_archive(root, mere)
            .unwrap()
            .get("take:1")
            .await
            .unwrap()
            .unwrap(),
        MARKER
    );
    let retained = retained_fixture(root, keys.persona, mere);
    assert_eq!(retained.get("opaque").await.unwrap().unwrap(), MARKER);
}

fn assert_private(dir: &Path) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            assert_private(&entry.path());
        } else {
            let bytes = fs::read(entry.path()).unwrap();
            assert!(
                !bytes.windows(MARKER.len()).any(|bytes| bytes == MARKER),
                "{}",
                entry.path().display()
            );
        }
    }
}

#[tokio::test]
async fn migrates_the_catalog_journal_archive_and_retained_store() {
    let tmp = tempfile::tempdir().unwrap();
    let keys = ReservoirCustody::fixture(PersonaId::from_uuid(Uuid::new_v4()));
    let (mere, raw) = seed(tmp.path(), keys.persona).await;
    drop(raw);
    verified(tmp.path(), &keys, mere).await;
    verified(tmp.path(), &keys, mere).await;
    assert_private(&reservoir_dir(tmp.path(), keys.persona));
}

#[tokio::test]
async fn a_restart_finishes_each_directory_switch_without_losing_records() {
    for moved in 0..=4 {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let keys = ReservoirCustody::fixture(PersonaId::from_uuid(Uuid::new_v4()));
        let (mere, raw) = seed(root, keys.persona).await;
        let index = raw.get(RESERVOIR_INDEX_SLOT).await.unwrap().unwrap();
        let id = Uuid::new_v4();
        prepare(root, &keys, &raw, &index, id).await.unwrap();
        let dir = reservoir_dir(root, keys.persona);
        let stage = scratch(&dir, id);
        if moved >= 1 {
            move_path(&dir.join(MERES_DIR), &stage.join("original-meres")).unwrap();
        }
        if moved >= 2 {
            move_path(
                &reservoir_dir(&stage, keys.persona).join(MERES_DIR),
                &dir.join(MERES_DIR),
            )
            .unwrap();
        }
        if moved >= 3 {
            let retained = PathBuf::from(mere.0.to_string()).join(RETAINED_DB_FILENAME);
            move_path(
                &stage.join("original-meres").join(&retained),
                &dir.join(MERES_DIR).join(&retained),
            )
            .unwrap();
        }
        drop(raw);
        if moved >= 4 {
            move_path(
                &reservoir_dir(&stage, keys.persona).join(RESERVOIR_DB_FILENAME),
                &dir.join(RESERVOIR_DB_FILENAME),
            )
            .unwrap();
        }
        verified(root, &keys, mere).await;
        assert!(!stage.exists());
        assert_private(&dir);
    }
}

#[tokio::test]
async fn an_interrupted_preparation_preserves_and_rechecks_legacy_writes() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let keys = ReservoirCustody::fixture(PersonaId::from_uuid(Uuid::new_v4()));
    let (mere, raw) = seed(root, keys.persona).await;
    let dir = catchment::mere_dir(root, keys.persona, mere);
    fs::write(dir.join("partial.jsonl"), b"unfinished").unwrap();
    drop(raw);
    assert!(
        open(root, &keys)
            .await
            .err()
            .unwrap()
            .contains("incomplete journal")
    );
    assert_eq!(fs::read(dir.join("partial.jsonl")).unwrap(), b"unfinished");
    let raw = open_reservoir_backend(root, keys.persona).unwrap();
    assert!(matches!(
        phase(&raw, &keys).await.unwrap(),
        Some(Phase::Preparing(_))
    ));
    drop(raw);
    fs::write(dir.join("partial.jsonl"), b"completed\n").unwrap();
    verified(root, &keys, mere).await;
    assert_eq!(
        keys.open_sessions(root, mere)
            .unwrap()
            .get("partial.jsonl/0000000000000000")
            .await
            .unwrap()
            .unwrap(),
        b"completed"
    );
}
