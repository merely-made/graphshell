use std::{
    collections::BTreeSet,
    sync::{Arc, RwLock},
};

use catchment::replica::{Refusal, SignedBy};
use incipit_session::personal_sync::GraphWriters;
use stickleback::{DataKeyring, GroupCiphertext};

pub(crate) struct SealingState {
    pub keys: Option<Arc<DataKeyring>>,
    pub current_roots: BTreeSet<[u8; 32]>,
    pub historical_roots: BTreeSet<[u8; 32]>,
    pub can_write: bool,
    pub revision: u64,
    pub writers: GraphWriters,
    /// Told whenever `writers` is replaced by newer documents.
    pub lists: tokio::sync::watch::Sender<()>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_reads_require_a_current_seat_and_current_local_key() {
        let root = [17; 32];
        let mut keys = DataKeyring::new();
        keys.rotate_random().unwrap();
        let state = Arc::new(RwLock::new(SealingState {
            keys: Some(Arc::new(keys)),
            current_roots: BTreeSet::from([root]),
            historical_roots: BTreeSet::from([root]),
            can_write: true,
            revision: 1,
            writers: GraphWriters::default(),
            lists: Default::default(),
        }));
        let seals = PersonalGraphSeals(state.clone());
        assert!(seals.current_reader(&root));
        assert!(!seals.current_reader(&[18; 32]));
        state.write().unwrap().current_roots.clear();
        assert!(
            !seals.current_reader(&root),
            "old readable history does not authorize stage work"
        );
        state.write().unwrap().current_roots.insert(root);
        state.write().unwrap().can_write = false;
        assert!(!seals.current_reader(&root));
        state.write().unwrap().can_write = true;
        state.write().unwrap().keys = None;
        assert!(!seals.current_reader(&root));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListedKeys {
    pub master: [u8; 32],
    pub author: [u8; 32],
    pub carrier: [u8; 32],
}

#[derive(Clone)]
pub struct PersonalGraphSeals(pub(crate) Arc<RwLock<SealingState>>);

impl PersonalGraphSeals {
    pub fn current_reader(&self, root: &[u8; 32]) -> bool {
        let state = self.0.read().unwrap();
        state.can_write
            && state
                .keys
                .as_ref()
                .is_some_and(|keys| keys.current_epoch().is_some())
            && state.current_roots.contains(root)
    }
    pub fn listed_root(&self, author: &[u8; 32]) -> Option<[u8; 32]> {
        self.0.read().unwrap().writers.master_of(author)
    }

    /// The persona an edit stands for, once a list ties its key to its device.
    pub(crate) fn root_of(&self, signed: SignedBy) -> Result<[u8; 32], Refusal> {
        let (key, device) = match signed {
            SignedBy::Master(root) => return Ok(root),
            SignedBy::Machine { key, device } => (key, device),
        };
        let writers = &self.0.read().unwrap().writers;
        let root = writers
            .master_of(&key)
            .ok_or_else(|| Refusal::Unlisted("no device list here names this machine".into()))?;
        if writers.carrier_of(&key) != Some(device) {
            return Err(Refusal::Never("this edit names another machine".into()));
        }
        Ok(root)
    }

    pub(crate) fn lists(&self) -> tokio::sync::watch::Receiver<()> {
        self.0.read().unwrap().lists.subscribe()
    }

    pub fn listed_keys(&self, carrier: &[u8; 32], label: &str) -> Option<ListedKeys> {
        let state = self.0.read().unwrap();
        state.writers.author_of_carrier(carrier)?;
        let listed = state.writers.documents().carrier(carrier).ok()?;
        let key = |role| listed.device().keys(role).get(label).copied();
        Some(ListedKeys {
            master: *listed.master(),
            author: key(insigne::document::Role::Author)?,
            carrier: key(insigne::document::Role::Carrier)?,
        })
    }

    pub fn revision(&self) -> u64 {
        self.0.read().unwrap().revision
    }

    pub fn can_write(&self) -> bool {
        self.0.read().unwrap().can_write
    }

    pub fn admits(&self, root: &[u8; 32], sealed: &GroupCiphertext) -> bool {
        let state = self.0.read().unwrap();
        state.current_roots.contains(root)
            || (state.historical_roots.contains(root)
                && state.keys.as_ref().is_some_and(|keys| {
                    keys.contains(&sealed.epoch) && keys.current_epoch() != Some(sealed.epoch)
                }))
    }

    pub fn seal(&self, clear: &[u8]) -> Result<GroupCiphertext, String> {
        let state = self.0.read().unwrap();
        if !state.can_write {
            return Err("this device is not a keyed reader of the personal graph".into());
        }
        state
            .keys
            .as_ref()
            .ok_or("personal graph has no data key")?
            .seal_random(clear)
            .map_err(|error| error.to_string())
    }

    pub fn open(&self, sealed: &GroupCiphertext) -> Result<Vec<u8>, String> {
        self.0
            .read()
            .unwrap()
            .keys
            .as_ref()
            .ok_or("this device has no personal graph data key")?
            .open(sealed)
            .map_err(|error| error.to_string())
    }
}
