use super::{FormeSession, WorkspacePreferences};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Default)]
pub struct FormeWriteFence {
    next: u64,
    pending: std::collections::BTreeMap<u64, Uuid>,
}
impl FormeWriteFence {
    pub fn retire(&mut self, owner: Uuid) -> u64 {
        self.next = self
            .next
            .checked_add(1)
            .expect("Forme write fence exhausted");
        self.pending.insert(self.next, owner);
        self.next
    }
    pub fn finish(&mut self, ticket: u64) {
        self.pending.remove(&ticket);
    }
    pub fn blocks(&self, owner: Uuid) -> bool {
        self.pending.values().any(|o| *o == owner)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormeLoadTicket {
    pub owner: Uuid,
    epoch: u64,
}
#[derive(Default)]
pub struct FormeLoadGate {
    epoch: u64,
    active: Option<FormeLoadTicket>,
}
impl FormeLoadGate {
    pub fn request(&mut self, owner: Uuid) -> FormeLoadTicket {
        self.epoch = self
            .epoch
            .checked_add(1)
            .expect("Forme load epoch exhausted");
        let ticket = FormeLoadTicket {
            owner,
            epoch: self.epoch,
        };
        self.active = Some(ticket);
        ticket
    }
    pub fn active(&self) -> Option<FormeLoadTicket> {
        self.active
    }
    pub fn accepts(&self, ticket: FormeLoadTicket, actual: Option<Uuid>) -> bool {
        self.active == Some(ticket) && actual == Some(ticket.owner)
    }
    pub fn finish_loaded<P: WorkspacePreferences + Serialize + for<'de> Deserialize<'de>>(
        &mut self,
        ticket: FormeLoadTicket,
        actual: Option<Uuid>,
        loaded: &FormeSession<P>,
    ) -> bool {
        if loaded.committed().document.graph_id != ticket.owner {
            return false;
        }
        self.finish_error(ticket, actual)
    }
    pub fn finish_error(&mut self, ticket: FormeLoadTicket, actual: Option<Uuid>) -> bool {
        if !self.accepts(ticket, actual) {
            return false;
        }
        self.active = None;
        true
    }
}
