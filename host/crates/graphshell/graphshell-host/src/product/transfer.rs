// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A codicil's transfer over a graph: the members an export names, the
//! snapshot and facets cut down to them, and the edits an import replays.

use std::collections::{BTreeMap, HashSet};

use incipit_session::access::ACCESS_HISTORY_FACET;
use kernel::graph::capture::{CapturedDelta, replay_captured_deltas_onto_checked};
use kernel::graph::node_facets::SEMANTIC_PROPERTIES;
use kernel::graph::{Graph, NodeFacetStore, import_edits};
use kernel::persistence::GraphSnapshot;
use mere::model::NodeProperty;
use mere::model::predicate_declarations::PREDICATE_DECLARATIONS_FACET;
use mere::model::resource::TAGGED_WITH_IRI;
use pandect::graph_placement::PlacementProfile;
use pandect::product_codicil::TransferScope;
use periplus::AcceptAll;
use uuid::Uuid;

use super::{
    ExportRequest, LOCAL_FILE_FACET, ProductError, materialize_snapshot, profiled_codicil_graph,
};

/// The old form an asserter-less claim is refused as (graphshell long-runs D85).
const NO_ASSERTER: &str = "an assertion with no asserter";

/// The edits that import a codicil into `live`, proved on a detached graph
/// before any is returned.
pub fn product_import_edits(
    live: &Graph,
    snapshot: GraphSnapshot,
    facets: NodeFacetStore,
    placement: Option<PlacementProfile>,
) -> Result<Vec<CapturedDelta>, ProductError> {
    let current = live.to_snapshot();
    // An assertion with no asserter is an old form: refused, never stamped.
    if snapshot
        .edges
        .iter()
        .map(|surface| &surface.edge)
        .chain(&snapshot.resource_edges)
        .flat_map(|edge| edge.retained_assertions())
        .any(|statement| statement.provenance_iri.is_none())
    {
        return Err(ProductError::OldForm(NO_ASSERTER));
    }
    // Validate raw handles before legacy surface materialization can coalesce them.
    incipit_session::snapshot_merge::try_merge_snapshots(&current, &snapshot)
        .map_err(|error| ProductError::InvalidCodicil(error.to_string()))?;
    let incoming = profiled_codicil_graph(snapshot, facets, placement)?;
    let incoming_snapshot = incoming.to_snapshot();
    let (joined, _) =
        incipit_session::snapshot_merge::try_merge_snapshots(&current, &incoming_snapshot)
            .map_err(|error| ProductError::InvalidCodicil(error.to_string()))?;
    let target = materialize_snapshot(&joined, placement)
        .map_err(|error| ProductError::InvalidCodicil(error.to_string()))?
        .to_snapshot();

    // Keep the existing surface-field and incoming-facet import rules.
    let mut surface_snapshot = incoming_snapshot;
    surface_snapshot.resources.clear();
    surface_snapshot.resource_edges.clear();
    surface_snapshot.shown_resources.clear();
    let surfaces = profiled_codicil_graph(surface_snapshot, incoming.facets().clone(), placement)?;
    let mut edits = import_edits(live, &surfaces);
    for record in &target.resources {
        if !current.resources.contains(record) {
            edits.push(CapturedDelta::ReplaySetResourceRecordById {
                resource_id: periplus::resource_id_from_canonical_iri(&record.canonical_iri)
                    .to_string(),
                record: Some(record.clone()),
            });
        }
    }
    let pairs = |snapshot: &GraphSnapshot| {
        let mut pairs = BTreeMap::<_, Vec<_>>::new();
        for edge in &snapshot.resource_edges {
            pairs
                .entry((edge.from_node_id.clone(), edge.to_node_id.clone()))
                .or_default()
                .push(edge.clone());
        }
        pairs
    };
    let held = pairs(&current);
    for ((from, to), edges) in pairs(&target) {
        if held.get(&(from.clone(), to.clone())) != Some(&edges) {
            edits.push(CapturedDelta::ReplaySetResourceEdgesByIds {
                from_resource_id: from,
                to_resource_id: to,
                edges,
            });
        }
    }
    for shown in &target.shown_resources {
        if !current.shown_resources.contains(shown) {
            edits.push(CapturedDelta::ReplaySetShownResourceById {
                surface_id: shown.surface_id.clone(),
                resource_id: Some(shown.resource_id.clone()),
            });
        }
    }

    // Prove the whole import on a detached graph before changing the live session.
    let mut scratch = live.clone();
    if edits
        .iter()
        .any(|edit| edit.replay_as(live.write_author()).into_write().is_err())
    {
        return Err(ProductError::InvalidCodicil(
            "an import edit cannot be replayed".into(),
        ));
    }
    replay_captured_deltas_onto_checked(&mut scratch, edits.clone())
        .map_err(|error| ProductError::InvalidCodicil(error.to_string()))?;
    scratch
        .validate_active_resource_assertion_handles()
        .map_err(|error| ProductError::InvalidCodicil(error.to_string()))?;
    // Confirm the entire requested overlay survived replay before admitting the batch.
    for (node_id, incoming_facets) in surfaces.facets().iter() {
        for (facet, expected) in incoming_facets.iter() {
            if scratch.facets().get(node_id, facet) != Some(expected) {
                return Err(ProductError::InvalidCodicil(format!(
                    "the import refused facet {} for node {node_id}",
                    facet.as_str()
                )));
            }
        }
    }
    let actual = scratch.to_snapshot();
    let resources = |snapshot: &GraphSnapshot| {
        snapshot
            .resources
            .iter()
            .map(|record| (record.canonical_iri.clone(), record.clone()))
            .collect::<BTreeMap<_, _>>()
    };
    if resources(&actual) != resources(&target)
        || actual.resource_edges != target.resource_edges
        || actual.shown_resources != target.shown_resources
    {
        return Err(ProductError::InvalidCodicil(
            "the import edits did not preserve the composed resource graph".into(),
        ));
    }
    let same_id = |a: &str, b: &str| match (Uuid::parse_str(a), Uuid::parse_str(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    };
    for (resource, expected) in joined
        .edges
        .iter()
        .map(|surface| (false, &surface.edge))
        .chain(joined.resource_edges.iter().map(|edge| (true, edge)))
    {
        for claim in expected.retained_assertions() {
            let edges: Vec<&mere::model::PersistedEdge> = if resource {
                actual.resource_edges.iter().collect()
            } else {
                actual.edges.iter().map(|surface| &surface.edge).collect()
            };
            if !edges.iter().any(|edge| {
                same_id(&edge.from_node_id, &expected.from_node_id)
                    && same_id(&edge.to_node_id, &expected.to_node_id)
                    && edge.retained_assertions().contains(claim)
            }) {
                return Err(ProductError::InvalidCodicil(format!(
                    "the import edits did not preserve assertion {:?}",
                    claim.statement_id
                )));
            }
        }
    }
    Ok(edits)
}

/// The members an export request names in `graph`.
pub fn transfer_members(
    graph: &Graph,
    request: &ExportRequest,
) -> Result<HashSet<Uuid>, ProductError> {
    if graph.get_node_by_id(request.focused).is_none() {
        return Err(ProductError::UnknownNode(request.focused));
    }
    let mut members = HashSet::new();
    match request.scope {
        TransferScope::ObjectOnly => {
            members.insert(request.focused);
        },
        TransferScope::DirectRelations => {
            let focused = graph
                .get_node_key_by_id(request.focused)
                .expect("validated above");
            members.insert(request.focused);
            for (_, relation) in graph.projected_relations() {
                if relation.from == focused || relation.to == focused {
                    if let Some(node) = graph.get_node(relation.from) {
                        members.insert(node.id);
                    }
                    if let Some(node) = graph.get_node(relation.to) {
                        members.insert(node.id);
                    }
                }
            }
        },
        TransferScope::SelectedSubgraph => {
            members.extend(
                request
                    .selected
                    .iter()
                    .copied()
                    .filter(|id| graph.get_node_by_id(*id).is_some()),
            );
        },
        TransferScope::SavedScene => {
            let scene = request.scene.as_ref().ok_or(ProductError::EmptySelection)?;
            members.extend(
                scene
                    .selected
                    .iter()
                    .copied()
                    .filter(|id| graph.get_node_by_id(*id).is_some()),
            );
        },
    }
    Ok(members)
}

/// `graph`'s snapshot cut down to `members` and what they need to read.
pub fn filtered_snapshot(
    graph: &Graph,
    members: &HashSet<Uuid>,
    exported_at_ms: u64,
) -> GraphSnapshot {
    let mut snapshot = graph.to_snapshot();
    let ids: HashSet<_> = members.iter().map(Uuid::to_string).collect();
    snapshot.nodes.retain(|node| ids.contains(&node.node_id));
    snapshot
        .edges
        .retain(|edge| ids.contains(&edge.from_node_id) && ids.contains(&edge.to_node_id));
    snapshot
        .shown_resources
        .retain(|shown| ids.contains(&shown.surface_id));
    let mut resource_ids: HashSet<_> = snapshot
        .shown_resources
        .iter()
        .map(|shown| shown.resource_id.clone())
        .collect();
    let tag_targets: Vec<_> = snapshot
        .resource_edges
        .iter()
        .filter(|edge| {
            resource_ids.contains(&edge.from_node_id)
                && edge
                    .retained_assertions()
                    .iter()
                    .any(|statement| statement.predicate == TAGGED_WITH_IRI)
        })
        .map(|edge| edge.to_node_id.clone())
        .collect();
    resource_ids.extend(tag_targets);
    let declaration_ids: HashSet<_> = snapshot
        .resources
        .iter()
        .filter(|resource| {
            resource
                .facets
                .iter()
                .any(|facet| facet.facet == PREDICATE_DECLARATIONS_FACET)
        })
        .map(|resource| {
            periplus::resource_id_from_canonical_iri(&resource.canonical_iri).to_string()
        })
        .collect();
    resource_ids.extend(
        members
            .iter()
            .filter_map(|id| graph.get_node_key_by_id(*id))
            .flat_map(|key| graph.node_properties(key).unwrap_or_default())
            .map(|property| {
                periplus::resource_id_from_canonical_iri(&property.predicate).to_string()
            })
            .filter(|id| declaration_ids.contains(id)),
    );
    loop {
        let mut needed: Vec<_> = snapshot
            .edges
            .iter()
            .map(|surface| &surface.edge)
            .chain(snapshot.resource_edges.iter().filter(|edge| {
                resource_ids.contains(&edge.from_node_id) && resource_ids.contains(&edge.to_node_id)
            }))
            .flat_map(|edge| edge.retained_assertions())
            .map(|statement| {
                periplus::resource_id_from_canonical_iri(&statement.predicate).to_string()
            })
            .filter(|id| declaration_ids.contains(id))
            .collect();
        needed.extend(
            snapshot
                .resources
                .iter()
                .filter(|resource| {
                    resource_ids.contains(
                        &periplus::resource_id_from_canonical_iri(&resource.canonical_iri)
                            .to_string(),
                    )
                })
                .flat_map(|resource| &resource.facets)
                .filter(|facet| facet.facet == SEMANTIC_PROPERTIES)
                .flat_map(|facet| {
                    serde_json::from_str::<Vec<NodeProperty>>(&facet.value_json).unwrap_or_default()
                })
                .map(|property| {
                    periplus::resource_id_from_canonical_iri(&property.predicate).to_string()
                })
                .filter(|id| declaration_ids.contains(id)),
        );
        let before = resource_ids.len();
        resource_ids.extend(needed);
        if resource_ids.len() == before {
            break;
        }
    }
    snapshot.resources.retain(|resource| {
        resource_ids.contains(
            &periplus::resource_id_from_canonical_iri(&resource.canonical_iri).to_string(),
        )
    });
    snapshot.resource_edges.retain(|edge| {
        resource_ids.contains(&edge.from_node_id) && resource_ids.contains(&edge.to_node_id)
    });
    snapshot.import_records.clear();
    snapshot.fields.clear();
    snapshot.couplings.clear();
    snapshot.navigation = Default::default();
    snapshot.timestamp_secs = exported_at_ms / 1_000;
    snapshot
}

/// `source`'s facets for `members`, with local file locations withheld unless asked for.
pub fn filtered_facets(
    source: &NodeFacetStore,
    members: &HashSet<Uuid>,
    include_local_file_locations: bool,
) -> NodeFacetStore {
    let mut facets = NodeFacetStore::new();
    for (node, node_facets) in source.iter() {
        if !members.contains(node) {
            continue;
        }
        for (facet, value) in node_facets.iter() {
            let mut value = value.clone();
            if !include_local_file_locations {
                if facet.as_str() == LOCAL_FILE_FACET {
                    continue;
                }
                if facet.as_str() == ACCESS_HISTORY_FACET {
                    match crate::local_locations::withhold_access_history(&value) {
                        Some(kept) => value = kept,
                        None => continue,
                    }
                }
            }
            facets
                .set(node.to_owned(), facet.clone(), value, &AcceptAll)
                .expect("AcceptAll cannot reject an exported facet");
        }
    }
    facets
}
