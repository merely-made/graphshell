// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A store and session journal written by the kernel: a varied graph
//! published through mere-kernel's addressable store, its semantic relation
//! naming its predicate by IRI text as records before L7 did.

use super::*;

const PREDICATE_TEXT: &str = "is in an old form this build does not read \
                              (a predicate named by IRI text alone); it is left as it is";

/// The addressable store and the session a kernel host wrote are refused by
/// name, record and journal entry, and left as they are (long-runs D77, D82).
#[test]
fn a_kernel_written_store_and_its_session_are_refused_by_name() {
    pollster::block_on(async {
        let backend = store("store/written.bin").await;
        let kernel = expected("store");
        let session_id = session_id(&kernel["session"]);
        let container = uuid_of(&kernel["container"]);
        let before = bytes(&backend).await;

        let resident = AddressableGraphStore::new(backend.clone(), container)
            .open(ResidencyRoots::default())
            .await;
        let Err(muniment::StoreError::Codec(refused)) = resident else {
            panic!("a pre-L7 addressable record is refused");
        };
        let record = format!("graphs/{container}/resident/");
        assert!(refused.starts_with(&record), "{refused}");
        assert!(refused.ends_with(PREDICATE_TEXT), "{refused}");

        let session = Sessions::new(backend.clone()).open(session_id).await;
        let Err(SessionError::Corrupt(refused)) = session else {
            panic!("a pre-L7 journal entry is refused");
        };
        assert_eq!(
            refused,
            format!(
                "sessions/{}/journal.jsonl/000000000000000b {PREDICATE_TEXT}",
                session_id.as_uuid()
            )
        );
        assert_eq!(bytes(&backend).await, before, "left as it is");
    });
}
