// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Which persona root each seat on a graph's lane stands for (persona
//! document D78, D83). An attested pre-key proves its root by its
//! attestation; a listed one names its persona and is signed by its
//! writer, and stands for that persona only while the graph's presented
//! documents list the writer under it.

use std::collections::{BTreeMap, BTreeSet};

use incipit_session::personal_sync::{GraphWriters, KeyAgreementEvent, KeyAgreementStep};
use stickleback::{GroupPrekeyBundle, GroupRecipientId, GroupSessionId};

/// The root a pre-key's seat stands for, if any.
pub fn seat_root(bundle: &GroupPrekeyBundle, writers: &GraphWriters) -> Option<[u8; 32]> {
    match bundle.listed_seat() {
        Ok(Some(seat)) => {
            (writers.master_of(&seat.author) == Some(seat.persona)).then_some(seat.persona)
        },
        Ok(None) => bundle.personae_root().ok(),
        Err(_) => None,
    }
}

/// Both directions of the lane's root and seat correspondence, read once.
///
/// A root has one seat per attested device and one per listed writer: a
/// later pre-key from the same device replaces its earlier one, which stays
/// resolvable to its root. Reading verifies a signature per pre-key, so a
/// pass reads the lane once rather than per question.
#[derive(Default)]
pub(crate) struct Seats {
    /// Root → its seats, keyed by the listed writer (`None` when attested).
    seats_of_root: BTreeMap<[u8; 32], BTreeMap<Option<[u8; 32]>, GroupRecipientId>>,
    /// Seat → its root and listed writer.
    root_of_seat: BTreeMap<GroupRecipientId, ([u8; 32], Option<[u8; 32]>)>,
}

impl Seats {
    /// Read `steps` for `graph`. A pre-key that will not decode, is another
    /// graph's, or stands for no root is passed over: one bad bundle must
    /// not stop the rest reconciling.
    pub(crate) fn read(
        graph: [u8; 32],
        steps: &[KeyAgreementStep],
        writers: &GraphWriters,
    ) -> Self {
        let mut seats = Self::default();
        for step in steps {
            let KeyAgreementEvent::Prekey(bytes) = &step.step else {
                continue;
            };
            let Ok(bundle) = GroupPrekeyBundle::from_bytes(bytes) else {
                continue;
            };
            if bundle.group != GroupSessionId(graph) {
                continue;
            }
            let Some(root) = seat_root(&bundle, writers) else {
                continue;
            };
            let writer = bundle.listed_seat().ok().flatten().map(|seat| seat.author);
            seats
                .seats_of_root
                .entry(root)
                .or_default()
                .insert(writer, bundle.recipient);
            seats.root_of_seat.insert(bundle.recipient, (root, writer));
        }
        seats
    }

    /// The seats a root's devices should hold, one per device: its listed
    /// seats, and its attested seat until one of those is in `members`.
    pub(crate) fn seats_of<'a>(
        &'a self,
        root: &[u8; 32],
        members: &'a [GroupRecipientId],
    ) -> impl Iterator<Item = GroupRecipientId> + 'a {
        let retired = self.retired(root, members);
        self.seats_of_root
            .get(root)
            .into_iter()
            .flat_map(|seats| seats.iter())
            .filter(move |(writer, _)| writer.is_some() || !retired)
            .map(|(_, seat)| *seat)
    }

    /// The root a seat stands for, earlier pre-keys included.
    pub(crate) fn root_of(&self, seat: &GroupRecipientId) -> Option<[u8; 32]> {
        self.root_of_seat.get(seat).map(|(root, _)| *root)
    }

    /// The root a seat stands for while it should hold one: an attested seat
    /// stops standing once a listed seat of its root is a member (D85).
    pub(crate) fn standing(
        &self,
        seat: &GroupRecipientId,
        members: &[GroupRecipientId],
    ) -> Option<[u8; 32]> {
        let (root, writer) = self.root_of_seat.get(seat)?;
        (writer.is_some() || !self.retired(root, members)).then_some(*root)
    }

    /// Whether `root`'s attested seat is retired: one of its listed seats is
    /// a member.
    fn retired(&self, root: &[u8; 32], members: &[GroupRecipientId]) -> bool {
        self.seats_of_root.get(root).is_some_and(|seats| {
            seats
                .iter()
                .any(|(writer, seat)| writer.is_some() && members.contains(seat))
        })
    }

    /// Every root a pre-key stands for, and the seated ones among them.
    fn roots(&self, members: &[GroupRecipientId]) -> (BTreeSet<[u8; 32]>, BTreeSet<[u8; 32]>) {
        let historical = self.root_of_seat.values().map(|(root, _)| *root).collect();
        let current = self
            .root_of_seat
            .iter()
            .filter(|(seat, _)| members.contains(seat))
            .map(|(_, (root, _))| *root)
            .collect();
        (current, historical)
    }
}

/// The roots whose operations this device may seal for and open now
/// (`current`) and ever (`historical`): its own, and each root a pre-key on
/// the lane stands for, current while one of its seats is a member.
pub(crate) fn sealing_roots(
    seats: &Seats,
    members: &[GroupRecipientId],
    mine: GroupRecipientId,
    own_root: [u8; 32],
) -> (BTreeSet<[u8; 32]>, BTreeSet<[u8; 32]>) {
    let (mut current, mut historical) = seats.roots(members);
    historical.insert(own_root);
    if members.contains(&mine) {
        current.insert(own_root);
    }
    (current, historical)
}

#[cfg(test)]
#[path = "graph_seats_tests.rs"]
pub(crate) mod tests;
