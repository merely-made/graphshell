// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Address-access facts over incipit-graph. The records, their schema and
//! their Eidetic lane are pandect's and re-exported; the three reads and
//! writes of a node's access history are copied from pandect's `access.rs`
//! (Mere 36a13570b) over this crate's graph.

pub use pandect::access::*;

use eidetic::PrivacyClass;
use kernel::graph::apply::{GraphDelta, GraphDeltaResult, apply_graph_delta};
use kernel::graph::{Graph, NodeKey};
use portolan::FacetId;
use uuid::Uuid;

/// An access history whose records carry only persona, device, time and
/// handler, before access records had ids (long-runs D88, B-G2).
pub const ACCESS_BEFORE_RECORD_IDS: &str = "an access history before record ids";

/// Whether `value` has the old history's shape: records holding exactly
/// persona, device, at_ms and handler.
fn is_old_history(value: &serde_json::Value) -> bool {
    const OLD: [&str; 4] = ["at_ms", "device", "handler", "persona"];
    let Some(records) = value.get("records").and_then(|records| records.as_array()) else {
        return false;
    };
    value.as_object().is_some_and(|object| object.len() == 1)
        && !records.is_empty()
        && records.iter().all(|record| {
            record.as_object().is_some_and(|fields| {
                fields.len() == OLD.len() && OLD.iter().all(|key| fields.contains_key(*key))
            })
        })
}

/// Read one node's access history. An absent facet is an empty history; one
/// in the old form is refused by name.
pub fn access_history(graph: &Graph, key: NodeKey) -> Result<AccessHistory, AccessError> {
    let node = graph.get_node(key).ok_or(AccessError::UnknownNode)?;
    let Some(value) = graph
        .facets()
        .get(&node.id, &FacetId::new(ACCESS_HISTORY_FACET))
    else {
        return Ok(AccessHistory::default());
    };
    serde_json::from_value::<AccessHistory>(value.clone()).map_err(|error| {
        if is_old_history(value) {
            let key = format!("{ACCESS_HISTORY_FACET} of {}", node.id);
            AccessError::InvalidFacet(serde::de::Error::custom(kernel::old_form::refusal(
                &key,
                ACCESS_BEFORE_RECORD_IDS,
            )))
        } else {
            AccessError::InvalidFacet(error)
        }
    })
}

/// Append an access through the host extension gate.
pub fn record_access(
    graph: &mut Graph,
    key: NodeKey,
    context: &AccessContext,
    handler: &str,
) -> Result<(), AccessError> {
    record_observation(
        graph,
        key,
        &AccessObservation {
            record_id: Uuid::new_v4(),
            action: AccessAction::Open,
            persona: context.persona.clone(),
            device: context.device.clone(),
            application: handler.to_string(),
            handler: handler.to_string(),
            at_ms: context.at_ms,
            dwell_ms: None,
            referring_container_id: None,
            referring_address: None,
            transition: AccessTransition::Unknown,
            capture_source: "graphshell.intent".to_string(),
            source_event_id: None,
            privacy: PrivacyClass::LocalOnly,
        },
    )
    .map(|_| ())
}

/// Append one complete observation to the derived node cache. Duplicate stable
/// record ids are idempotent. The caller separately saves the same record as
/// the append-only Eidetic authority.
pub fn record_observation(
    graph: &mut Graph,
    key: NodeKey,
    observation: &AccessObservation,
) -> Result<(AccessRecord, bool), AccessError> {
    let node_id = graph
        .get_node(key)
        .map(|node| node.id)
        .ok_or(AccessError::UnknownNode)?;
    let address = graph
        .get_node(key)
        .map(|node| node.url().to_string())
        .ok_or(AccessError::UnknownNode)?;
    let mut history = access_history(graph, key)?;
    let record = AccessRecord {
        record_id: observation.record_id,
        container_id: node_id,
        address,
        action: observation.action,
        persona: observation.persona.clone(),
        device: observation.device.clone(),
        application: observation.application.clone(),
        at_ms: observation.at_ms,
        handler: observation.handler.clone(),
        dwell_ms: observation.dwell_ms,
        referring_container_id: observation.referring_container_id,
        referring_address: observation.referring_address.clone(),
        transition: observation.transition,
        capture_source: observation.capture_source.clone(),
        source_event_id: observation.source_event_id.clone(),
        privacy: observation.privacy,
    };
    if history
        .records
        .iter()
        .any(|existing| existing.record_id == record.record_id)
    {
        return Ok((record, false));
    }
    history.records.push(record.clone());
    let value = serde_json::to_value(history).expect("AccessHistory always serializes");
    let updated = apply_graph_delta(
        graph,
        GraphDelta::SetNodeFacet {
            key,
            facet: ACCESS_HISTORY_FACET.to_string(),
            value,
        },
    );
    debug_assert_eq!(updated, GraphDeltaResult::NodeMetadataUpdated(true));
    Ok((record, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use euclid::default::Point2D;
    use kernel::graph::fixtures::GraphFixtures;

    fn history(graph: &mut Graph, key: NodeKey, value: serde_json::Value) {
        apply_graph_delta(
            graph,
            GraphDelta::SetNodeFacet {
                key,
                facet: ACCESS_HISTORY_FACET.to_string(),
                value,
            },
        );
    }

    /// Long-runs D88 (B-G2): the history before record ids is refused by
    /// name and left as it is; a current history is the control.
    #[test]
    fn an_access_history_before_record_ids_is_refused_by_name() {
        let mut graph = Graph::new();
        let key = graph.add_node("https://a.test/".into(), Point2D::new(0.0, 0.0));
        let context = AccessContext {
            persona: "p".into(),
            device: "d".into(),
            at_ms: 5,
        };
        record_access(&mut graph, key, &context, "viewer").unwrap();
        assert_eq!(access_history(&graph, key).unwrap().records.len(), 1);

        let old = serde_json::json!({ "records": [
            { "persona": "p", "device": "d", "at_ms": 5, "handler": "viewer" }
        ] });
        history(&mut graph, key, old.clone());
        let error = access_history(&graph, key).unwrap_err().to_string();
        assert!(
            error.contains(&format!(
                "in an old form this build does not read ({ACCESS_BEFORE_RECORD_IDS})"
            )),
            "{error}"
        );
        let id = graph.get_node(key).unwrap().id;
        let held = graph.facets().get(&id, &FacetId::new(ACCESS_HISTORY_FACET));
        assert_eq!(held, Some(&old), "left as it is");
        assert!(record_access(&mut graph, key, &context, "viewer").is_err());
    }
}
