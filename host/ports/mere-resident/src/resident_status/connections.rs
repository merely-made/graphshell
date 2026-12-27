use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{ResidentStatusSource};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConnectionV1 {
    pub app: String,
    pub route: String,
    pub identity: ostiary::declaration::IdentityBasis,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer: Option<String>,
}

#[derive(Clone)]
pub struct ConnectionLedger {
    status: ResidentStatusSource,
    entries: Arc<std::sync::Mutex<(u64, std::collections::BTreeMap<u64, AppConnectionV1>)>>,
}

pub struct LedgerEntry {
    ledger: ConnectionLedger,
    id: u64,
}

impl ConnectionLedger {
    pub fn new(status: ResidentStatusSource) -> Self {
        Self {
            status,
            entries: Arc::default(),
        }
    }

    pub fn enter(&self, connection: AppConnectionV1) -> LedgerEntry {
        let id = {
            let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
            entries.0 += 1;
            let id = entries.0;
            entries.1.insert(id, connection);
            id
        };
        self.publish();
        LedgerEntry {
            ledger: self.clone(),
            id,
        }
    }

    fn publish(&self) {
        let connections: Vec<_> = self
            .entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .1
            .values()
            .cloned()
            .collect();
        self.status.update(|status| status.connections = connections);
    }
}

impl Drop for LedgerEntry {
    fn drop(&mut self) {
        self.ledger
            .entries
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .1
            .remove(&self.id);
        self.ledger.publish();
    }
}
