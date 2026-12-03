// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A personal-sync projection, and a stored legacy translation receipt refused.

use super::*;

/// The personal graph a replica's store holds projects into incipit-graph
/// through [`IncipitFold`] exactly as it projected into the kernel's through
/// `KernelFold`, and a session journal the kernel began from that projection
/// reopens over incipit at the kernel's digest.
#[cfg(all(feature = "personal-sync", not(target_arch = "wasm32")))]
#[test]
fn a_personal_sync_projection_and_its_session_journal_read_over_incipit() {
    use identity::{IdentityProvider, InMemoryProvider};
    use incipit_session::personal_sync::{IncipitFold, PersonalFold};
    use pandect::personal_sync::{
        PersonalGraphError, PersonalGraphEvent, PersonalGraphReplica, SyncRoster, SyncSelection,
    };
    const GRAPH: [u8; 32] = [0x5c; 32];

    /// The incipit fold with one arm dropped, for the comparison's control.
    struct DropsTags;
    impl PersonalFold<Graph> for DropsTags {
        fn apply(
            &self,
            graph: &mut Graph,
            asserter_iri: &str,
            fallback_id: &str,
            event: &PersonalGraphEvent,
        ) -> Result<(), PersonalGraphError> {
            match event {
                PersonalGraphEvent::AddTag { .. } => Ok(()),
                other => IncipitFold.apply(graph, asserter_iri, fallback_id, other),
            }
        }
        fn set_access_history(
            &self,
            graph: &mut Graph,
            node: Uuid,
            history: pandect::access::AccessHistory,
        ) {
            IncipitFold.set_access_history(graph, node, history);
        }
    }

    fn hex(bytes: &[u8; 32]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    pollster::block_on(async {
        let kernel = expected("sync");
        // The replica's identity, roster and selection, as the kernel's had.
        let identity = InMemoryProvider::from_seed([0x5d; 32]);
        let roster = SyncRoster::new([identity.master_public_key().to_bytes()]);
        let selection = || {
            SyncSelection::default()
                .with_facets(["cross.note"])
                .with_access_records(true)
                .with_saved_scenes(true)
        };
        let replica = PersonalGraphReplica::for_identity(
            store("sync/replica.bin").await,
            GRAPH,
            &identity,
            roster,
            selection(),
        )
        .unwrap();

        let ours = replica.projection_with(&IncipitFold).await.unwrap();
        assert_eq!(
            unclocked(incipit_whole(&ours.graph)),
            unclocked(today_whole(&kernel["projection"]))
        );
        assert_eq!(ours.graph.nodes().count(), 2);
        assert_eq!(json!(ours.access_records.len()), kernel["access_records"]);
        let writers: Vec<Value> = ours
            .writers
            .iter()
            .map(|w| json!([hex(&w.operation), hex(&w.signer), hex(&w.stable_subject)]))
            .collect();
        assert_eq!(json!(writers), kernel["writers"]);
        let projected = incipit_session::personal_sync::materialize(
            &replica.sync_store(),
            GRAPH,
            replica.roster(),
            None,
            &selection(),
        )
        .await
        .unwrap();
        assert_eq!(
            unclocked(incipit_whole(&projected.graph)),
            unclocked(today_whole(&kernel["projection"]))
        );
        // Control: a fold that drops one arm projects another graph.
        let dropped = replica.projection_with(&DropsTags).await.unwrap();
        assert_ne!(
            unclocked(incipit_whole(&dropped.graph)),
            unclocked(today_whole(&kernel["projection"]))
        );

        // The session the kernel began from its projection reopens over
        // incipit at the same digest and graph.
        let reopened = Sessions::new(store("sync/session.bin").await)
            .open(session_id(&kernel["session"]))
            .await
            .unwrap();
        assert_eq!(
            incipit_whole(reopened.graph()),
            today_whole(&kernel["graph"])
        );
        assert_eq!(json!(live_digest(&reopened)), kernel["live_digest"]);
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
