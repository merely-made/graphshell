// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The admitted-connection ledger the status reports.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{ResidentStatusSource};

/// One admitted application connection, as status reports it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConnectionV1 {
    pub app: String,
    pub route: String,
    /// What the label rests on: development mode, a macOS signature, a
    /// Windows image (the same-user posture of a path) or a process Djinn
    /// launched.
    pub identity: ostiary::declaration::IdentityBasis,
    /// The OS account of the peer, where the OS said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer: Option<String>,
}

/// Keeps [`ResidentStatusV1::connections`] current: the door enters each
/// connection it admits, and the entry leaves when the connection ends.
#[derive(Clone)]
pub struct ConnectionLedger {
    status: ResidentStatusSource,
    entries: Arc<std::sync::Mutex<(u64, std::collections::BTreeMap<u64, AppConnectionV1>)>>,
}

/// An entry in the ledger, removed when dropped.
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

    /// Enter `connection` until the returned entry is dropped.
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
