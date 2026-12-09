// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! A personal graph's door (persona document D57, D58, D64): its rule is
//! the graph's live roster, and an attested device proves itself with the
//! attestation of its transport key under the graph's writer salt. The
//! graph's lane and its sibling lanes join behind this one gate, and a
//! roster change judges every lane's sessions again.

use std::sync::{Arc, Mutex, PoisonError, RwLock};

use incipit_session::personal_sync::{
    SyncRoster, personal_graph_identity_salt, personal_graph_proof, personal_graph_proof_admits,
};
use murm_sync::{Directory, DocumentGate, Offered, Uuid};
use personae::{IdentityError, IdentityProvider};
use tokio::sync::watch;

type Follower = Box<dyn Fn() -> bool + Send + Sync>;

/// An attested device's offer at `graph`'s door: its attestation.
pub(crate) fn attested_offer<P: IdentityProvider + ?Sized>(
    identity: &P,
    graph: [u8; 32],
) -> Result<Offered, IdentityError> {
    let attestation = identity.attest_derived_key(&personal_graph_identity_salt(graph))?;
    Ok(Offered::Proof(personal_graph_proof(&attestation)))
}

/// The gate, the roster it reads, and the lanes judged when it changes.
pub(crate) struct PersonalGraphDoor {
    roster: Arc<RwLock<SyncRoster>>,
    gate: Arc<DocumentGate>,
    followers: Mutex<Vec<Follower>>,
    changes: watch::Sender<SyncRoster>,
}

impl PersonalGraphDoor {
    /// The door for `graph`: personas `roster` admits, with `offer` as this
    /// device's: its attestation, or its persona's documents when listed.
    pub(crate) fn open(offer: Offered, graph: [u8; 32], roster: SyncRoster) -> Self {
        let live = Arc::new(RwLock::new(roster.clone()));
        let (rule, proof) = (Arc::clone(&live), Arc::clone(&live));
        let accepts = move |id: &Uuid, master: &[u8; 32]| {
            *id == insigne::persona_uuid(master) && read(&rule).admits(master)
        };
        let gate = DocumentGate::new(Directory::new(), accepts, move || offer.clone()).with_proof(
            move |peer, bytes| {
                personal_graph_proof_admits(graph, &read(&proof), peer.to_bytes(), bytes)
            },
        );
        Self {
            roster: live,
            gate: Arc::new(gate),
            followers: Mutex::new(Vec::new()),
            changes: watch::Sender::new(roster),
        }
    }

    pub(crate) fn gate(&self) -> Arc<DocumentGate> {
        Arc::clone(&self.gate)
    }

    /// Take `roster` as the rule, tell the lanes, and say whether it changed.
    /// The caller judges the graph's own lane again.
    pub(crate) fn set_roster(&self, roster: SyncRoster) -> bool {
        let changed = {
            let mut held = self.roster.write().unwrap_or_else(PoisonError::into_inner);
            let changed = *held != roster;
            *held = roster.clone();
            changed
        };
        if changed {
            self.followers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|follower| follower());
            self.changes.send_replace(roster);
        }
        changed
    }

    /// Call `follower` on each roster change, so a sibling lane judges its
    /// sessions again; kept while it answers `true`.
    pub(crate) fn follow(&self, follower: impl Fn() -> bool + Send + Sync + 'static) {
        self.followers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Box::new(follower));
    }

    /// The roster as it changes, for a space beside the graph that takes the
    /// same personas.
    pub(crate) fn roster_changes(&self) -> watch::Receiver<SyncRoster> {
        self.changes.subscribe()
    }
}

fn read(roster: &RwLock<SyncRoster>) -> std::sync::RwLockReadGuard<'_, SyncRoster> {
    roster.read().unwrap_or_else(PoisonError::into_inner)
}
