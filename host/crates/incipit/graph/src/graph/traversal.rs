// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Traversal: the surface's navigation events between a pair, moved out of
//! the engine (declared-lens D22). A family with no predicate, so it is
//! event-shaped: each event carries its trigger, and the pair keeps rollups
//! that survive eviction. The stored shape is the one the engine wrote, and
//! triggers keep their stored names (fork F-B).

use rkyv::{Archive, Deserialize, Serialize};
use uuid::Uuid;

use super::UuidAsBytes;

/// What set off a traversal. Stored by variant name.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Archive,
    Serialize,
    Deserialize,
    serde::Serialize,
    serde::Deserialize,
)]
#[rkyv(derive(Debug, PartialEq))]
pub enum NavigationTrigger {
    Unknown,
    LinkClick,
    Back,
    Forward,
    AddressBarEntry,
    PanePromotion,
    Programmatic,
    /// Server redirect (3xx) or meta-refresh.
    Redirect,
    /// Navigation re-issued by a session restore.
    ReopenSession,
    /// In-document anchor (fragment) jump.
    JumpAnchor,
    /// Find-in-page-style within-document jump.
    InPageSearchJump,
    /// Imported from another browser's history.
    ImportedHistory,
}

impl NavigationTrigger {
    pub fn contributes_to_forward_count(self) -> bool {
        !matches!(self, Self::Back)
    }
}

/// One traversal event. `id` is minted when the event is recorded (engine
/// split D195); `recorded_by` is its recorder's asserter IRI (D198);
/// `browsing_session` the idle-gap session it belongs to (D200, D202).
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    Archive,
    Serialize,
    Deserialize,
    serde::Serialize,
    serde::Deserialize,
)]
#[rkyv(derive(Debug, PartialEq))]
pub struct Traversal {
    pub timestamp_ms: u64,
    pub trigger: NavigationTrigger,
    #[rkyv(with = UuidAsBytes)]
    pub id: Uuid,
    pub recorded_by: String,
    #[rkyv(with = UuidAsBytes)]
    pub browsing_session: Uuid,
}

impl Traversal {
    /// A new event recorded at `timestamp_ms`, with a fresh id.
    pub fn at(
        timestamp_ms: u64,
        trigger: NavigationTrigger,
        recorded_by: impl Into<String>,
        browsing_session: Uuid,
    ) -> Self {
        Self {
            timestamp_ms,
            trigger,
            id: fresh_id(),
            recorded_by: recorded_by.into(),
            browsing_session,
        }
    }
}

/// OS randomness is native-only; a wasm host's id comes from the engine's
/// device-safe statement minter instead.
fn fresh_id() -> Uuid {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Uuid::new_v4()
    }
    #[cfg(target_arch = "wasm32")]
    {
        let minted = mere::model::mint_local_statement_id();
        Uuid::new_v5(&Uuid::NAMESPACE_OID, minted.as_bytes())
    }
}

/// Rollups kept even when events are evicted.
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    Archive,
    Serialize,
    Deserialize,
    serde::Serialize,
    serde::Deserialize,
)]
#[rkyv(derive(Debug, PartialEq))]
pub struct EdgeMetrics {
    pub total_navigations: u64,
    pub forward_navigations: u64,
    pub backward_navigations: u64,
    pub last_navigated_at: Option<u64>,
}

impl EdgeMetrics {
    fn record(&mut self, traversal: &Traversal) {
        self.total_navigations = self.total_navigations.saturating_add(1);
        if traversal.trigger.contributes_to_forward_count() {
            self.forward_navigations = self.forward_navigations.saturating_add(1);
        } else {
            self.backward_navigations = self.backward_navigations.saturating_add(1);
        }
        self.last_navigated_at = Some(traversal.timestamp_ms);
    }
}

/// A pair's traversal events and their rollups.
#[derive(
    Debug,
    Clone,
    Default,
    PartialEq,
    Eq,
    Archive,
    Serialize,
    Deserialize,
    serde::Serialize,
    serde::Deserialize,
)]
#[rkyv(derive(Debug, PartialEq))]
pub struct TraversalData {
    #[serde(default)]
    pub traversals: Vec<Traversal>,
    #[serde(default)]
    pub metrics: EdgeMetrics,
}

impl TraversalData {
    pub fn push(&mut self, traversal: Traversal) {
        self.metrics.record(&traversal);
        self.traversals.push(traversal);
    }
}
