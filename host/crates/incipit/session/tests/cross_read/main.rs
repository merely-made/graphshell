// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! What pandect wrote over mere-kernel, frozen in
//! `tests/fixtures/kernel_written` when Mere retired the kernel (engine split
//! lane 4). It predates L7, so since long-runs D82 each case is refused by
//! name through incipit-session over incipit-graph and left as it is; a
//! relation-free codicil still opens.

use std::collections::BTreeMap;

use incipit_session::IncipitSessions;
use incipit_session::addressable_graph::{AddressableGraphStore, ResidencyRoots};
use muniment::{Backend, MemoryBackend};
use pandect::{SessionError, SessionId};
use serde_json::{Value, json};

#[path = "../common/kernel_written.rs"]
mod kernel_written;
use kernel_written::{expected, store, uuid_of};

type Graph = kernel::graph::Graph;
type Sessions = pandect::MereSessions<MemoryBackend, Graph>;

fn session_id(value: &Value) -> SessionId {
    SessionId::from_uuid(uuid_of(value))
}

/// Every key and value the store holds.
async fn bytes(backend: &MemoryBackend) -> BTreeMap<String, Vec<u8>> {
    let mut held = BTreeMap::new();
    for key in backend.list("").await.unwrap() {
        if let Some(value) = backend.get(&key).await.unwrap() {
            held.insert(key, value);
        }
    }
    held
}

mod codicil;
mod store;
mod sync_legacy;
