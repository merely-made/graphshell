// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Checked load admits one row per assertion handle.
use super::ResourceSnapshotError;
use crate::graph::Graph;
use crate::graph::assertion_handles_tests::claimed_pair;
use crate::persistence::GraphSnapshot;
use uuid::Uuid;

fn refused(snapshot: &GraphSnapshot) -> String {
    let loads = [
        Graph::try_from_snapshot(snapshot).err(),
        Graph::try_from_recorded_snapshot(snapshot).err(),
    ];
    for error in &loads {
        assert!(matches!(
            error,
            Some(ResourceSnapshotError::RepeatedAssertionHandle(_))
        ));
    }
    loads[0].as_ref().unwrap().to_string()
}

#[test]
fn checked_load_refuses_a_resource_row_copied_verbatim_and_keeps_the_original() {
    let (graph, ..) = claimed_pair();
    let snapshot = graph.to_snapshot();
    assert!(Graph::try_from_snapshot(&snapshot).is_ok());
    assert!(Graph::try_from_recorded_snapshot(&snapshot).is_ok());
    let mut copied = snapshot;
    copied.resource_edges.push(copied.resource_edges[0].clone());
    assert!(refused(&copied).contains("one handle means one row"));
}

#[test]
fn repeated_surface_rows_are_refused_and_schema_zero_no_longer_holds_them() {
    let (graph, ..) = claimed_pair();
    let mut snapshot = graph.to_snapshot();
    let resource_row = snapshot.resource_edges.remove(0);
    let mut surface_row = resource_row.clone();
    surface_row.from_node_id = Uuid::from_u128(1).to_string();
    surface_row.to_node_id = Uuid::from_u128(2).to_string();
    snapshot.edges = vec![surface_row.clone().into(), surface_row.into()];
    snapshot.assertion_schema = 0;
    assert_eq!(
        Graph::try_from_snapshot(&snapshot).err(),
        Some(ResourceSnapshotError::OldForm(
            crate::old_form::SNAPSHOT_BEFORE_ASSERTION_SCHEMA
        ))
    );
    snapshot.assertion_schema = 1;
    refused(&snapshot);
}
