use muniment::Backend;
use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard, PoisonError};
use stickleback::domain::RevisionId;

pub(super) const BATCH: usize = 32;

pub(super) struct Verdicts<B> {
    backend: B,
    prefix: Option<String>,
    accepted: Mutex<Accepted>,
}

#[derive(Default)]
struct Accepted {
    all: BTreeSet<RevisionId>,
    unsaved: Vec<RevisionId>,
}

impl<B: Backend> Verdicts<B> {
    pub(super) fn new(backend: B) -> Self {
        Self {
            backend,
            prefix: None,
            accepted: Mutex::default(),
        }
    }

    fn accepted(&self) -> MutexGuard<'_, Accepted> {
        self.accepted.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) async fn recall(&mut self, judge: Option<[u8; 32]>) -> Result<(), String> {
        let Some(judge) = judge else {
            return Ok(());
        };
        let prefix = format!("mere.accepted/v1/{}/", blake3::Hash::from_bytes(judge));
        let keys = self.backend.list(&prefix).await;
        for key in keys.map_err(|e| e.to_string())? {
            let batch = self.backend.get(&key).await.map_err(|e| e.to_string())?;
            let batch = batch.unwrap_or_default();
            let (ids, []) = batch.as_chunks::<32>() else {
                return Err("a stored list of accepted revisions is damaged".into());
            };
            self.accepted().all.extend(ids);
        }
        self.prefix = Some(prefix);
        Ok(())
    }

    pub(super) fn holds(&self, id: &RevisionId) -> bool {
        self.accepted().all.contains(id)
    }

    pub(super) fn add<'a>(&self, ids: impl IntoIterator<Item = &'a RevisionId>) {
        let mut accepted = self.accepted();
        for id in ids {
            if accepted.all.insert(*id) && self.prefix.is_some() {
                accepted.unsaved.push(*id);
            }
        }
    }

    pub(super) async fn keep(&self, at_least: usize) {
        let Some(prefix) = &self.prefix else {
            return;
        };
        let unsaved = self.accepted().unsaved.clone();
        let Some(first) = unsaved.first().filter(|_| unsaved.len() >= at_least) else {
            return;
        };
        let key = format!("{prefix}{}", blake3::Hash::from_bytes(*first));
        match self.backend.put(&key, unsaved.as_flattened()).await {
            Ok(_) => drop(self.accepted().unsaved.drain(..unsaved.len())),
            Err(error) => tracing::warn!(%error, "accepted revisions will be checked again"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use muniment::MemoryBackend;

    #[test]
    fn a_validator_keeps_its_own_verdicts_and_another_starts_over() {
        pollster::block_on(async {
            let backend = MemoryBackend::new();
            let open = async |judge| {
                let mut verdicts = Verdicts::new(backend.clone());
                verdicts.recall(judge).await.unwrap();
                verdicts
            };
            let ids: Vec<RevisionId> = (0..40).map(|n| [n; 32]).collect();
            let first = open(Some([1; 32])).await;
            first.add(&ids[..31]);
            first.keep(BATCH).await;
            assert!(!open(Some([1; 32])).await.holds(&ids[0]));
            first.add(&ids[..32]);
            first.keep(BATCH).await;
            first.add(&ids);
            first.keep(1).await;
            let again = open(Some([1; 32])).await;
            assert!(ids.iter().all(|id| again.holds(id)));
            assert!(!open(Some([2; 32])).await.holds(&ids[0]));
            assert!(!open(None).await.holds(&ids[0]));
        });
    }
}
