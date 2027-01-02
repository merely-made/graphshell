use super::*;
use p2panda_core::{Topic, VerifyingKey};
use p2panda_store::topics::TopicStore;
use stickleback::CausalEntry;

const LOG: u64 = 0;

#[derive(Clone, Default)]
pub(super) struct History {
    pub(super) transferred: promotion::Bindings,
    entries: Vec<CausalEntry<u64>>,
    devices: BTreeMap<RevisionId, [u8; 32]>,
    read: BTreeMap<[u8; 32], u32>,
}

impl History {
    pub(super) fn entries(&self) -> &[CausalEntry<u64>] {
        &self.entries
    }

    pub(super) fn device(&self, id: &RevisionId) -> Option<[u8; 32]> {
        self.devices.get(id).copied()
    }

    pub(super) async fn read_on<B: Backend + Clone + Send + Sync + 'static>(
        &mut self,
        log: &DomainLog<B>,
    ) -> Result<BTreeMap<RevisionId, DomainOperation>, String> {
        let topic = Topic::from(log.topic);
        let authors: BTreeMap<VerifyingKey, Vec<u64>> =
            TopicStore::<Topic, VerifyingKey, u64>::resolve(&log.store, &topic)
                .await
                .map_err(|e| e.to_string())?;
        let mut read = BTreeMap::new();
        for (writer, _) in authors.iter().filter(|(_, logs)| logs.contains(&LOG)) {
            let after = self.read.get(writer.as_bytes()).copied();
            let new = log.store.get_log_entries(writer, &LOG, after, None).await;
            for (op, _) in new.map_err(|e| e.to_string())?.unwrap_or_default() {
                let id = *op.hash.as_bytes();
                self.read.insert(*writer.as_bytes(), op.header.seq_num);
                self.devices.insert(id, op.header.extensions.device);
                self.entries.push(entry(&op));
                read.insert(id, op);
            }
        }
        Ok(read)
    }
}
