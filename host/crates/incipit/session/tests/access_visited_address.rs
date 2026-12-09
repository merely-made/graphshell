// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A node's access history keeps the address that was visited (synthesis D39),
//! not the node's current URL, while the existing writers keep the old rule.

use eidetic::PrivacyClass;
use incipit_session::access::{
    AccessAction, AccessObservation, AccessTransition, access_history, record_observation,
    record_observation_at,
};
use kernel::graph::Graph;
use kernel::graph::apply::add_node;
use uuid::Uuid;

const CURRENT: &str = "https://example.org/current";
const EARLIER: &str = "https://example.org/earlier";

fn observation(id: u128) -> AccessObservation {
    AccessObservation {
        record_id: Uuid::from_u128(id),
        action: AccessAction::Open,
        persona: "persona".into(),
        device: "device".into(),
        application: "app".into(),
        handler: "app".into(),
        at_ms: id as u64,
        dwell_ms: None,
        referring_container_id: None,
        referring_address: None,
        transition: AccessTransition::UrlTyped,
        capture_source: "test".into(),
        source_event_id: None,
        privacy: PrivacyClass::TrustedPeersOnly,
    }
}

#[test]
fn a_visit_keeps_its_own_address_and_the_default_still_takes_the_node_url() {
    let mut graph = Graph::new();
    let key = add_node(&mut graph, Some(Uuid::from_u128(9)), CURRENT.into(), Default::default());
    let node_id = graph.get_node(key).expect("node").id;

    let (earlier, added) = record_observation_at(&mut graph, key, &observation(1), EARLIER)
        .expect("visit recorded at its address");
    assert!(added);
    assert_eq!(earlier.address, EARLIER);
    assert_eq!(earlier.container_id, node_id);

    let (current, _) = record_observation(&mut graph, key, &observation(2)).expect("existing path");
    assert_eq!(current.address, CURRENT);

    let history = access_history(&graph, key).expect("history");
    let addresses: Vec<_> = history.records.iter().map(|r| r.address.as_str()).collect();
    assert_eq!(addresses, [EARLIER, CURRENT]);
}

#[test]
fn a_repeated_record_id_is_not_added_twice() {
    let mut graph = Graph::new();
    let key = add_node(&mut graph, Some(Uuid::from_u128(9)), CURRENT.into(), Default::default());
    record_observation_at(&mut graph, key, &observation(1), EARLIER).expect("first");
    let (_, added) =
        record_observation_at(&mut graph, key, &observation(1), "https://example.org/x")
            .expect("second");
    assert!(!added);
    assert_eq!(access_history(&graph, key).expect("history").records.len(), 1);
}
