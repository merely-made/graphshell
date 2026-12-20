use euclid::default::Point2D;
use std::collections::BTreeMap;
use uuid::Uuid;

use super::super::import_records::import_records_from_legacy_provenance;
use super::super::*;
use crate::address::{address_from_url, detect_mime};
use crate::persistence::{
    GraphSnapshot, PersistedCouplingResponse, PersistedFieldExtent, PersistedFieldLifecycle,
    PersistedNodeSelector, PersistedSurfaceEdge,
};

use crate::persistence_surface_edge::restore_surface_edge;
pub(crate) use mere::model::edge_decode::payload_from_persisted;

impl Graph {
    pub(crate) fn restore_persisted_edge(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        pedge: &PersistedSurfaceEdge,
    ) {
        let existing = self.find_edge_key(from, to);
        let mut payload = existing
            .and_then(|key| self.inner.edge(key))
            .map(|e| (**e).clone())
            .unwrap_or_else(SurfaceEdge::new);
        let structural_changes = restore_surface_edge(&mut payload, pedge);
        if pedge.traversal.is_some() || !payload.is_empty() {
            match existing {
                Some(key) => *self.get_edge_mut(key).expect("existing edge") = payload,
                None => {
                    self.connect_surface(from, to, payload);
                },
            }
        }
        for _ in 0..structural_changes {
            self.bump_revision();
        }
    }
}

#[path = "from/materialize.rs"]
mod materialize;
