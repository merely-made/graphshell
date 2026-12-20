use std::sync::{Arc, Mutex, PoisonError, RwLock};

use incipit_session::personal_sync::SyncRoster;
use murm_sync::{Directory, DocumentGate, Offered, Uuid};
use tokio::sync::watch;

type Follower = Box<dyn Fn() -> bool + Send + Sync>;

#[cfg(test)]
pub(crate) fn attested_offer<P: personae::IdentityProvider + ?Sized>(
    identity: &P,
    graph: [u8; 32],
) -> Result<Offered, personae::IdentityError> {
    use incipit_session::personal_sync::{personal_graph_identity_salt, personal_graph_proof};
    let attestation = identity.attest_derived_key(&personal_graph_identity_salt(graph))?;
    Ok(Offered::Proof(personal_graph_proof(&attestation)))
}

pub(crate) struct PersonalGraphDoor {
    roster: Arc<RwLock<SyncRoster>>,
    gate: Arc<DocumentGate>,
    offer: Offered,
    followers: Mutex<Vec<Follower>>,
    changes: watch::Sender<SyncRoster>,
}

impl PersonalGraphDoor {
    pub(crate) fn open(offer: Offered, roster: SyncRoster) -> Self {
        let live = Arc::new(RwLock::new(roster.clone()));
        let rule = Arc::clone(&live);
        let accepts = move |id: &Uuid, master: &[u8; 32]| {
            *id == insigne::persona_uuid(master) && read(&rule).admits(master)
        };
        let shared_offer = offer.clone();
        let gate = DocumentGate::new(Directory::new(), accepts, move || shared_offer.clone());
        Self {
            roster: live,
            gate: Arc::new(gate),
            offer,
            followers: Mutex::new(Vec::new()),
            changes: watch::Sender::new(roster),
        }
    }

    pub(crate) fn gate(&self) -> Arc<DocumentGate> {
        Arc::clone(&self.gate)
    }

    pub(crate) fn private_persona(&self, principal: [u8; 32]) -> Arc<DocumentGate> {
        let roster = self.roster.clone();
        let offer = self.offer.clone();
        Arc::new(DocumentGate::new(
            Directory::new(),
            move |id: &Uuid, master: &[u8; 32]| {
                *master == principal
                    && *id == insigne::persona_uuid(master)
                    && read(&roster).admits(master)
            },
            move || offer.clone(),
        ))
    }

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

    pub(crate) fn follow(&self, follower: impl Fn() -> bool + Send + Sync + 'static) {
        self.followers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Box::new(follower));
    }

    pub(crate) fn roster_changes(&self) -> watch::Receiver<SyncRoster> {
        self.changes.subscribe()
    }
}

fn read(roster: &RwLock<SyncRoster>) -> std::sync::RwLockReadGuard<'_, SyncRoster> {
    roster.read().unwrap_or_else(PoisonError::into_inner)
}
