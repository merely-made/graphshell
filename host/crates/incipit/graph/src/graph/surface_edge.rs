// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The surface's own edge record (declared-lens D22): the engine's assertion
//! payload, classified by the workspace vocabulary, beside the pair's
//! traversal events, which the engine no longer holds. It reads as its
//! payload; the methods here are the ones traversal changes.

use std::collections::BTreeSet;
use std::ops::{Deref, DerefMut};

use mere::model::{EdgePayload, RelationSelector};
use mere::profile::intern::TermId;
use portolan::{Classified, Predicated, RelationClass};
use rkyv::{Archive, Deserialize, Serialize};

use super::traversal::{EdgeMetrics, Traversal, TraversalData};
use crate::workspace::{self, ids};

#[derive(Debug, Clone, PartialEq, Eq, Archive, Serialize, Deserialize)]
pub struct SurfaceEdge {
    pub payload: EdgePayload,
    pub traversal: Option<TraversalData>,
}

impl SurfaceEdge {
    /// An empty edge that classifies by the workspace vocabulary.
    pub fn new() -> Self {
        Self::from_payload(EdgePayload::new())
    }

    /// `payload`, reclassified by the workspace vocabulary.
    pub fn from_payload(mut payload: EdgePayload) -> Self {
        payload.set_vocabulary(workspace::vocabulary());
        Self {
            payload,
            traversal: None,
        }
    }

    pub fn payload(&self) -> &EdgePayload {
        &self.payload
    }

    pub fn traversal_data(&self) -> Option<&TraversalData> {
        self.traversal.as_ref()
    }

    pub fn traversals(&self) -> &[Traversal] {
        self.traversal
            .as_ref()
            .map_or(&[], |data| data.traversals.as_slice())
    }

    pub fn metrics(&self) -> EdgeMetrics {
        self.traversal
            .as_ref()
            .map(|data| data.metrics)
            .unwrap_or_default()
    }

    pub fn push_traversal(&mut self, traversal: Traversal) {
        self.traversal
            .get_or_insert_with(TraversalData::default)
            .push(traversal);
    }

    /// Whether `selector` names the traversal family.
    pub fn is_traversal(selector: &RelationSelector) -> bool {
        matches!(selector, RelationSelector::Family(f) if f == workspace::iri(ids::FAMILY_TRAVERSAL))
    }

    pub fn has_relation(&self, selector: &RelationSelector) -> bool {
        if Self::is_traversal(selector) {
            return self.traversal.is_some();
        }
        self.payload.has_relation(selector)
    }

    /// Physical removal of the selected relations; traversal goes whole.
    pub fn retract_relation(&mut self, selector: &RelationSelector) -> bool {
        if Self::is_traversal(selector) {
            return self.traversal.take().is_some();
        }
        self.payload.retract_relation(selector)
    }

    pub fn is_empty(&self) -> bool {
        self.payload.is_empty() && self.traversal.is_none()
    }

    /// The families of the held records, traversal included.
    pub fn families(&self) -> BTreeSet<TermId> {
        let mut families = self.payload.families();
        if self.traversal.is_some() {
            families.insert(ids::FAMILY_TRAVERSAL);
        }
        families
    }

    pub fn has_held_topology(&self) -> bool {
        self.traversal.is_some() || self.payload.has_held_topology()
    }

    /// Whether a held arrangement record outlasts the session.
    pub fn has_durable_arrangement_relation(&self) -> bool {
        self.held_arrangement()
            .any(|p| !self.vocabulary().is_session_only(p))
    }

    /// Whether a held arrangement record lasts only the session.
    pub fn has_session_arrangement_relation(&self) -> bool {
        self.held_arrangement()
            .any(|p| self.vocabulary().is_session_only(p))
    }

    fn held_arrangement(&self) -> impl Iterator<Item = &str> {
        self.payload
            .held_predicates(ids::FAMILY_ARRANGEMENT)
            .into_iter()
    }
}

impl Default for SurfaceEdge {
    fn default() -> Self {
        Self::new()
    }
}

impl From<EdgePayload> for SurfaceEdge {
    fn from(payload: EdgePayload) -> Self {
        Self::from_payload(payload)
    }
}

impl Deref for SurfaceEdge {
    type Target = EdgePayload;
    fn deref(&self) -> &EdgePayload {
        &self.payload
    }
}

impl DerefMut for SurfaceEdge {
    fn deref_mut(&mut self) -> &mut EdgePayload {
        &mut self.payload
    }
}

impl Predicated for SurfaceEdge {
    fn predicate(&self) -> Option<&str> {
        self.payload.predicate()
    }
}

impl Classified for SurfaceEdge {
    fn class(&self) -> RelationClass {
        self.payload.class()
    }
}

/// One relation bucket in either stratum, as a read sees it: a surface edge
/// with its traversal, or a resource edge's payload. It reads as its payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelationRef<'a> {
    Surface(&'a SurfaceEdge),
    Resource(&'a EdgePayload),
}

impl<'a> RelationRef<'a> {
    pub fn payload(self) -> &'a EdgePayload {
        match self {
            Self::Surface(edge) => &edge.payload,
            Self::Resource(payload) => payload,
        }
    }

    pub fn traversal_data(self) -> Option<&'a TraversalData> {
        match self {
            Self::Surface(edge) => edge.traversal.as_ref(),
            Self::Resource(_) => None,
        }
    }

    pub fn traversals(self) -> &'a [Traversal] {
        match self {
            Self::Surface(edge) => edge.traversals(),
            Self::Resource(_) => &[],
        }
    }

    pub fn metrics(self) -> EdgeMetrics {
        self.traversal_data()
            .map(|data| data.metrics)
            .unwrap_or_default()
    }

    pub fn has_relation(self, selector: &RelationSelector) -> bool {
        match self {
            Self::Surface(edge) => edge.has_relation(selector),
            Self::Resource(payload) => payload.has_relation(selector),
        }
    }

    pub fn families(self) -> BTreeSet<TermId> {
        match self {
            Self::Surface(edge) => edge.families(),
            Self::Resource(payload) => payload.families(),
        }
    }

    pub fn has_held_topology(self) -> bool {
        match self {
            Self::Surface(edge) => edge.has_held_topology(),
            Self::Resource(payload) => payload.has_held_topology(),
        }
    }
}

impl Deref for RelationRef<'_> {
    type Target = EdgePayload;
    fn deref(&self) -> &EdgePayload {
        self.payload()
    }
}
