#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use muniment::{Backend, MemoryBackend, WriteOp};
use serde_json::Value;

pub const STORE_FIXTURE: &[u8] = b"incipit-session.kernel-store-fixture/v1\n";

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/kernel_written")
        .join(name)
}

pub fn held(name: &str) -> BTreeMap<String, Vec<u8>> {
    let bytes = std::fs::read(path(name)).unwrap();
    let body = bytes
        .strip_prefix(STORE_FIXTURE)
        .unwrap_or_else(|| panic!("{name} lacks the store fixture header"));
    postcard::from_bytes(body).unwrap()
}

pub async fn store(name: &str) -> MemoryBackend {
    let backend = MemoryBackend::new();
    let ops: Vec<WriteOp> = held(name)
        .into_iter()
        .map(|(key, value)| WriteOp::Put { key, value })
        .collect();
    backend.apply(&ops).await.unwrap();
    backend
}

pub fn expected(case: &str) -> Value {
    serde_json::from_slice(&std::fs::read(path(&format!("{case}/expected.json"))).unwrap()).unwrap()
}

pub fn uuid_of(value: &Value) -> uuid::Uuid {
    value.as_str().unwrap().parse().unwrap()
}
