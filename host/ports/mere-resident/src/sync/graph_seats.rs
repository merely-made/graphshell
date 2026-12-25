use std::collections::{BTreeMap, BTreeSet};

use incipit_session::personal_sync::{GraphWriters, KeyAgreementEvent, KeyAgreementStep};
use stickleback::{GroupPrekeyBundle, GroupRecipientId, GroupSessionId};

pub fn seat_root(bundle: &GroupPrekeyBundle, writers: &GraphWriters) -> Option<[u8; 32]> {
    match bundle.listed_seat() {
        Ok(Some(seat)) => {
            (writers.master_of(&seat.author) == Some(seat.persona)).then_some(seat.persona)
        },
        Ok(None) => bundle.personae_root().ok(),
        Err(_) => None,
    }
}

#[derive(Default)]
pub(crate) struct Seats {
    seats_of_root: BTreeMap<[u8; 32], BTreeMap<Option<[u8; 32]>, GroupRecipientId>>,
    root_of_seat: BTreeMap<GroupRecipientId, ([u8; 32], Option<[u8; 32]>)>,
}

impl Seats {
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

    pub(crate) fn root_of(&self, seat: &GroupRecipientId) -> Option<[u8; 32]> {
        self.root_of_seat.get(seat).map(|(root, _)| *root)
    }

    pub(crate) fn standing(
        &self,
        seat: &GroupRecipientId,
        members: &[GroupRecipientId],
    ) -> Option<[u8; 32]> {
        let (root, writer) = self.root_of_seat.get(seat)?;
        (writer.is_some() || !self.retired(root, members)).then_some(*root)
    }

    fn retired(&self, root: &[u8; 32], members: &[GroupRecipientId]) -> bool {
        self.seats_of_root.get(root).is_some_and(|seats| {
            seats
                .iter()
                .any(|(writer, seat)| writer.is_some() && members.contains(seat))
        })
    }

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
