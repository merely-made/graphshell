use std::ops::{Deref, DerefMut};

use mere::model::{
    PersistedEdge, PersistedSemanticEdgeData, PersistedSemanticStatement, PersistedSubKinds,
    edge_decode, edge_encode,
};
use rkyv::{Archive, Deserialize, Serialize};

use crate::graph::surface_edge::SurfaceEdge;
use crate::graph::traversal::TraversalData;
use crate::workspace;

#[derive(Archive, Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct PersistedSurfaceEdge {
    pub edge: PersistedEdge,
    pub traversal: Option<TraversalData>,
    pub arrangement: Option<PersistedSubKinds>,
}

impl PersistedSurfaceEdge {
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

pub trait EdgeRecord {
    fn edge(&self) -> &PersistedEdge;
    fn edge_mut(&mut self) -> &mut PersistedEdge;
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
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let w = Wire::deserialize(deserializer)?;
        let edge = Self {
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
        };
        if edge.has_legacy_assertion_data() {
            return Err(crate::old_form::refuse(crate::old_form::FAMILY_NAMES));
        }
        Ok(edge)
    }
}

pub fn surface_edge_from_persisted(pedge: &PersistedSurfaceEdge) -> SurfaceEdge {
    let mut edge = SurfaceEdge::new();
    restore_surface_edge(&mut edge, pedge);
    edge
}

pub fn restore_surface_edge(edge: &mut SurfaceEdge, pedge: &PersistedSurfaceEdge) -> usize {
    edge.payload.set_vocabulary(workspace::vocabulary());
    let changes = edge_decode::restore_persisted_payload(&mut edge.payload, pedge);
    if let Some(traversal) = &pedge.traversal {
        edge.traversal = Some(traversal.clone());
    }
    changes
}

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
