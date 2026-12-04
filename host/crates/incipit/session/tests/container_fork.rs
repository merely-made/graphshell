// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0
#![cfg(not(target_arch = "wasm32"))]

//! pandect's container-fork tests (Mere 675fd8111, `tests/container_fork.rs`)
//! over incipit-graph, whose component fork they test (engine split D272).

//! A component fork carries every facet of the donor container to its own
//! container, naming no namespace (engine split D134). The donor store in
//! `tests/fixtures/pre_p4_container_facets_store` was written by the code
//! before the change and before L7, so it is refused by name (long-runs D82).

use std::fs;
use std::path::Path;

use incipit_session::IncipitSessions;
use kernel::graph::{CapturedDelta, Graph};
use mere::model::author::Author;
use muniment::{DirectoryBackend, MemoryBackend};
use pandect::{SessionError, SessionId};
use uuid::Uuid;

type MereSessions<B> = pandect::MereSessions<B, Graph>;

fn author() -> Author {
    Author::person("persona-a").via("turnstone")
}

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn add(n: u128) -> CapturedDelta {
    CapturedDelta::ReplayAddNodeWithIdIfMissing {
        id: id(n).to_string(),
        url: format!("https://{n}.test/"),
        position: [0.0, 0.0],
    }
}

/// The store predates L7: its baseline names predicates by IRI text, so the
/// donor is refused by name and left as it is (long-runs D77, D82).
#[test]
fn a_store_written_before_the_change_is_refused_by_name() {
    let dir = tempfile::tempdir().unwrap();
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pre_p4_container_facets_store");
    copy_tree(&fixture, dir.path());

    pollster::block_on(async {
        let mere = MereSessions::new(DirectoryBackend::open(dir.path()).unwrap());
        let Err(SessionError::Corrupt(refused)) = mere.open(SessionId::from_uuid(id(0x5E55))).await
        else {
            panic!("a pre-L7 store is refused");
        };
        assert_eq!(
            refused,
            "sessions/00000000-0000-0000-0000-000000005e55/baseline.json is in an old form this \
             build does not read (a predicate named by IRI text alone); it is left as it is"
        );
    });
}

#[test]
fn a_donor_with_no_container_facets_leaves_the_fork_with_none() {
    pollster::block_on(async {
        let mere = MereSessions::new(MemoryBackend::new());
        let manifest = mere.mint(author(), None).await.unwrap();
        let mut donor = mere.open(manifest.session_id).await.unwrap();
        donor.apply(author(), vec![add(1), add(2)]).await.unwrap();
        let fork = mere.fork_component(&donor, id(1), author()).await.unwrap();
        let fork = mere.open(fork.session_id).await.unwrap();
        let container = *fork.manifest().root_graph_id.as_uuid();
        assert!(
            fork.graph().facets().facets_of(&container).is_none(),
            "nothing is written, so a scene read gives the defaults it gave before"
        );
    });
}
