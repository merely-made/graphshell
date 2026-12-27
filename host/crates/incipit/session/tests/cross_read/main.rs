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
