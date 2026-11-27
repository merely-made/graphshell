// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A surface edge as a snapshot and a journal store it (declared-lens D22):
//! the engine's persisted edge, the pair's traversal events, and the
//! arrangement sidecar engines before L7 wrote, read and never written (D17).
//! JSON writes the pair, the records and any traversal, flat as before; a
//! positional format keeps every field in place.

use std::ops::{Deref, DerefMut};

use mere::model::relation::legacy;
use mere::model::{
    EdgePayload, GraphStratum, PersistedEdge, PersistedSemanticEdgeData,
    PersistedSemanticStatement, PersistedSubKinds, edge_decode, edge_encode,
};
use rkyv::{Archive, Deserialize, Serialize};

use crate::graph::surface_edge::SurfaceEdge;
use crate::graph::traversal::TraversalData;
use crate::workspace;

#[derive(Archive, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PersistedSurfaceEdge {
    pub edge: PersistedEdge,
    pub traversal: Option<TraversalData>,
    /// Legacy arrangement sidecar by sub-kind name: read when the edge has no
    /// records, never written.
    pub arrangement: Option<PersistedSubKinds>,
}

impl PersistedSurfaceEdge {
    /// An edge holding `assertions` and `traversal`, as every new write is.
    pub fn of(
        from_node_id: String,
        to_node_id: String,
        assertions: Vec<PersistedSemanticStatement>,
        traversal: Option<TraversalData>,
    ) -> Self {
        Self {
            edge: PersistedEdge::of(from_node_id, to_node_id, assertions),
            traversal,
            arrangement: None,
        }
    }

    pub fn has_legacy_assertion_data(&self) -> bool {
        self.edge.has_legacy_assertion_data()
            || self
                .arrangement
                .as_ref()
                .is_some_and(|data| !data.sub_kinds.is_empty())
    }
}

impl From<PersistedEdge> for PersistedSurfaceEdge {
    fn from(edge: PersistedEdge) -> Self {
        Self {
            edge,
            traversal: None,
            arrangement: None,
        }
    }
}

impl Deref for PersistedSurfaceEdge {
    type Target = PersistedEdge;
    fn deref(&self) -> &PersistedEdge {
        &self.edge
    }
}

impl DerefMut for PersistedSurfaceEdge {
    fn deref_mut(&mut self) -> &mut PersistedEdge {
        &mut self.edge
    }
}

/// An edge in either stratum's persisted form: the engine's, or the
/// surface's record around it.
pub trait EdgeRecord {
    fn edge(&self) -> &PersistedEdge;
    fn edge_mut(&mut self) -> &mut PersistedEdge;
    /// Whether the row holds anything besides its assertion records.
    fn sidecars(&self) -> bool;
}

impl EdgeRecord for PersistedEdge {
    fn edge(&self) -> &PersistedEdge {
        self
    }
    fn edge_mut(&mut self) -> &mut PersistedEdge {
        self
    }
    fn sidecars(&self) -> bool {
        self.containment.is_some()
            || self.imported.is_some()
            || self.provenance.is_some()
            || self.has_legacy_assertion_data()
    }
}

impl EdgeRecord for PersistedSurfaceEdge {
    fn edge(&self) -> &PersistedEdge {
        &self.edge
    }
    fn edge_mut(&mut self) -> &mut PersistedEdge {
        &mut self.edge
    }
    fn sidecars(&self) -> bool {
        self.traversal.is_some() || self.arrangement.is_some() || self.edge.sidecars()
    }
}

/// The positional field order, and every field JSON may hold.
#[derive(serde::Serialize, serde::Deserialize)]
struct Wire {
    from_node_id: String,
    to_node_id: String,
    #[serde(default)]
    semantic: Option<PersistedSemanticEdgeData>,
    #[serde(default)]
    containment: Option<PersistedSubKinds>,
    #[serde(default)]
    imported: Option<PersistedSubKinds>,
    #[serde(default)]
    provenance: Option<PersistedSubKinds>,
    #[serde(default)]
    arrangement: Option<PersistedSubKinds>,
    #[serde(default)]
    assertions: Option<Vec<PersistedSemanticStatement>>,
    #[serde(default)]
    traversal: Option<TraversalData>,
}

impl serde::Serialize for PersistedSurfaceEdge {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;

        let e = &self.edge;
        if !serializer.is_human_readable() {
            return Wire {
                from_node_id: e.from_node_id.clone(),
                to_node_id: e.to_node_id.clone(),
                semantic: e.semantic.clone(),
                containment: e.containment.clone(),
                imported: e.imported.clone(),
                provenance: e.provenance.clone(),
                arrangement: self.arrangement.clone(),
                assertions: e.assertions.clone(),
                traversal: self.traversal.clone(),
            }
            .serialize(serializer);
        }
        let fields =
            2 + usize::from(e.assertions.is_some()) + usize::from(self.traversal.is_some());
        let mut state = serializer.serialize_struct("PersistedEdge", fields)?;
        state.serialize_field("from_node_id", &e.from_node_id)?;
        state.serialize_field("to_node_id", &e.to_node_id)?;
        if let Some(traversal) = &self.traversal {
            state.serialize_field("traversal", traversal)?;
        }
        if let Some(assertions) = &e.assertions {
            state.serialize_field("assertions", assertions)?;
        }
        state.end()
    }
}

impl<'de> serde::Deserialize<'de> for PersistedSurfaceEdge {
    /// Reads every shape engines wrote; `families` and the other enum-named
    /// fields before L7 are not read (D17).
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let w = Wire::deserialize(deserializer)?;
        Ok(Self {
            edge: PersistedEdge {
                from_node_id: w.from_node_id,
                to_node_id: w.to_node_id,
                semantic: w.semantic,
                containment: w.containment,
                imported: w.imported,
                provenance: w.provenance,
                assertions: w.assertions,
            },
            traversal: w.traversal,
            arrangement: w.arrangement,
        })
    }
}

/// A surface edge from its persisted form, classified by the workspace vocabulary.
pub fn surface_edge_from_persisted_at(
    pedge: &PersistedSurfaceEdge,
    stratum: GraphStratum,
    ordinal: usize,
) -> SurfaceEdge {
    let mut edge = SurfaceEdge::new();
    restore_surface_edge_at(&mut edge, pedge, stratum, ordinal);
    edge
}

/// [`surface_edge_from_persisted_at`] at the first ordinal of the surface.
pub fn surface_edge_from_persisted(pedge: &PersistedSurfaceEdge) -> SurfaceEdge {
    surface_edge_from_persisted_at(pedge, GraphStratum::Surface, 0)
}

/// Merge a persisted edge into `edge`; report structural insertions.
pub fn restore_surface_edge(edge: &mut SurfaceEdge, pedge: &PersistedSurfaceEdge) -> usize {
    restore_surface_edge_at(edge, pedge, GraphStratum::Surface, 0)
}

pub fn restore_surface_edge_at(
    edge: &mut SurfaceEdge,
    pedge: &PersistedSurfaceEdge,
    stratum: GraphStratum,
    ordinal: usize,
) -> usize {
    edge.payload.set_vocabulary(workspace::vocabulary());
    let mut changes = edge_decode::restore_payload_at(&mut edge.payload, pedge, stratum, ordinal);
    if pedge.assertions.is_none() {
        changes += restore_legacy_arrangement(&mut edge.payload, pedge, stratum, ordinal);
    }
    if let Some(traversal) = &pedge.traversal {
        edge.traversal = Some(traversal.clone());
    }
    changes
}

/// The arrangement sidecar's names as workspace predicates, under the
/// one-time legacy ids the engine gives its own sidecars. A name that is not
/// a workspace term (a retired arrangement kind) is dropped.
fn restore_legacy_arrangement(
    payload: &mut EdgePayload,
    pedge: &PersistedSurfaceEdge,
    stratum: GraphStratum,
    ordinal: usize,
) -> usize {
    let Some(sidecar) = &pedge.arrangement else {
        return 0;
    };
    let mut changes = 0;
    for name in &sidecar.sub_kinds {
        let predicate = legacy::predicate_iri("Arrangement", name);
        if !workspace::is_workspace_term(&predicate) || !payload.assert_relation(&predicate) {
            continue;
        }
        changes += 1;
        let id = edge_decode::legacy_assertion_id(pedge, stratum, ordinal, &predicate);
        if let Some(record) = payload
            .assertions
            .statements
            .iter_mut()
            .rev()
            .find(|s| s.predicate == predicate)
        {
            record.statement_id = id;
            record.normalize_legacy_asserter();
        }
    }
    payload.assertions.rebuild_compat();
    changes
}

/// The persisted form of a surface pair: its records less the session-only
/// ones, and its traversal.
pub fn persisted_surface_edge(
    from_node_id: String,
    to_node_id: String,
    edge: &SurfaceEdge,
) -> PersistedSurfaceEdge {
    PersistedSurfaceEdge {
        edge: edge_encode::persisted_edge_with_ids(from_node_id, to_node_id, &edge.payload),
        traversal: edge.traversal.clone(),
        arrangement: None,
    }
}
