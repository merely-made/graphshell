use super::{AnyError, ensure};
use eidetic::pack::{ASSET, PackHeader, Part, SignedPack, WASM_COMPONENT};
use personae::{IdentityProvider, InMemoryProvider};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub fn seal(
    owner: &InMemoryProvider,
    id: &str,
    label: &str,
    version: &str,
    part: Part,
    asks: &[&str],
) -> Result<Vec<u8>, AnyError> {
    let id = format!("https://example.test/packs/{id}");
    let mut header = PackHeader::participant(&id, version, "MIT OR Apache-2.0", label);
    header.scopes = asks.iter().map(|ask| ask.to_string()).collect();
    header.parts = vec![part];
    Ok(SignedPack::seal(&header, owner.master_keypair())?)
}

pub fn open(
    bytes: &[u8],
    contributor: &str,
    blobs: &BTreeMap<[u8; 32], Vec<u8>>,
) -> Result<SignedPack, AnyError> {
    let pack = SignedPack::open(bytes)?;
    ensure(
        pack.signer_hex() == contributor,
        "contribution does not name pack author",
    )?;
    for part in &pack.header.parts {
        let bytes = blobs
            .get(part.digest.0.as_bytes())
            .ok_or("pack part missing")?;
        ensure(part.holds(bytes), "pack part hash or size mismatch")?;
    }
    Ok(pack)
}

pub fn component(bytes: &[u8]) -> Part {
    Part::of("library.wasm", WASM_COMPONENT, "application/wasm", bytes)
}

pub fn page(bytes: &[u8]) -> Part {
    Part::of("index.gmi", ASSET, "text/gemini", bytes)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub title: String,
    pub author: String,
    pub revision: String,
    pub url: String,
    pub bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Catalogue {
    pub query: String,
    pub entries: Vec<Entry>,
}
