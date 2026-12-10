// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A personal-sync projection, and a stored legacy translation receipt refused.

use std::sync::Arc;

use super::*;

/// The replica the kernel's host synced holds events signed before L7, so
/// its projection is refused naming the operation and the form, and the
/// session the kernel began from it is refused by name (long-runs D82, D87).
#[cfg(all(feature = "personal-sync", not(target_arch = "wasm32")))]
#[test]
fn a_personal_sync_replica_and_its_session_written_before_l7_are_refused_by_name() {
    use identity::{IdentityProvider, InMemoryProvider};
    use incipit_session::personal_sync::IncipitFold;
    use pandect::personal_sync::{
        PersonalGraphError, PersonalGraphReplica, PersonalGraphWireError, SyncRoster, SyncSelection,
    };
    const GRAPH: [u8; 32] = [0x5c; 32];

    pollster::block_on(async {
        let kernel = expected("sync");
        // The replica's identity, roster and selection, as the kernel's had.
        let identity = Arc::new(InMemoryProvider::from_seed([0x5d; 32]));
        let roster = SyncRoster::new([identity.master_public_key().to_bytes()]);
        let selection = SyncSelection::default()
            .with_facets(["cross.note"])
            .with_access_records(true)
            .with_saved_scenes(true);
        let replica = PersonalGraphReplica::for_identity(
            store("sync/replica.bin").await,
            GRAPH,
            identity.clone(),
            roster,
            selection,
        )
        .unwrap();

        let Err(PersonalGraphError::Wire(PersonalGraphWireError::OldForm { operation, form })) =
            replica.projection_with(&IncipitFold).await
        else {
            panic!("a pre-L7 signed event is refused");
        };
        assert_eq!(form, "relations named by family and sub-kind");
        let writers = kernel["writers"].as_array().unwrap();
        assert!(
            writers.iter().any(|writer| writer[0] == json!(operation)),
            "{operation} is one of the replica's operations"
        );

        let session = Sessions::new(store("sync/session.bin").await)
            .open(session_id(&kernel["session"]))
            .await;
        let Err(SessionError::Corrupt(refused)) = session else {
            panic!("a pre-L7 session is refused");
        };
        assert!(refused.starts_with("sessions/"), "{refused}");
        assert!(
            refused.contains(" is in an old form this build does not read (")
                && refused.ends_with("; it is left as it is"),
            "{refused}"
        );
    });
}

/// A session holding a stored `LegacySurfaceV1` translation receipt, which
/// only the kernel's sessions wrote, is an old form (long-runs D78): it is
/// refused naming the receipt, never opened empty, and left as it is.
#[test]
fn a_stored_legacy_receipt_is_refused_by_name() {
    pollster::block_on(async {
        let backend = store("legacy/session.bin").await;
        let kernel = expected("legacy");
        let session_id = session_id(&kernel["session"]);
        let receipt = format!("sessions/{}/legacy-translation.json", session_id.as_uuid());
        let stored = backend.get(&receipt).await.unwrap();
        assert!(stored.is_some(), "a stored receipt");

        let opened = Sessions::new(backend.clone()).open(session_id).await;
        match opened {
            Err(SessionError::Corrupt(why)) => {
                assert!(why.contains(&receipt), "the refusal names the receipt: {why}")
            },
            Err(other) => panic!("refused as {other:?}"),
            Ok(session) => panic!(
                "opened with {} nodes",
                session.graph().nodes().count()
            ),
        }
        assert_eq!(
            backend.get(&receipt).await.unwrap(),
            stored,
            "the receipt is left as it is"
        );
    });
}
