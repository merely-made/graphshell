mod wire_custody;
pub(crate) use wire_custody::WireCustody;

use super::{BlobHash, BlobLease, PERSONAL_STAGE_LEASE, PeerID, PersonalSyncHost};
use catchment::{MereBlobRef, MereRecord, StoreCustody};
use muniment::{Backend, RedbBackend, WriteOp};
use p2panda_core::cbor::{decode_cbor_strict, encode_cbor};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, path::Path};
use stickleback::GroupCiphertext;
use tokio::sync::Mutex;
use uuid::Uuid;

const HEADER: &[u8] = b"mere/domain-media/v1\0";
const INDEX: &str = "fetched/v1";

fn origin(reference: &MereBlobRef) -> Uuid {
    Uuid::new_v5(&reference.mere.0, &reference.transport)
}

#[derive(Serialize, Deserialize)]
struct Cached {
    hash: [u8; 32],
    bytes: u64,
}

pub struct DomainMediaCache {
    store: RedbBackend,
    budget: u64,
    entries: Mutex<VecDeque<Cached>>,
}

impl DomainMediaCache {
    pub async fn open(path: &Path, budget: u64) -> Result<Self, String> {
        let store = RedbBackend::open(path).map_err(err)?;
        let entries = store
            .get(INDEX)
            .await
            .map_err(err)?
            .map(|raw| serde_json::from_slice(&raw))
            .transpose()
            .map_err(err)?
            .unwrap_or_default();
        let cache = Self {
            store,
            budget,
            entries: Mutex::new(entries),
        };
        cache.update(None, None).await?;
        Ok(cache)
    }

    fn slot(hash: [u8; 32]) -> String {
        format!("body/{}", blake3::Hash::from_bytes(hash))
    }

    pub(super) async fn cached(&self, hash: [u8; 32]) -> Result<Option<Vec<u8>>, String> {
        self.store.get(&Self::slot(hash)).await.map_err(err)
    }

    #[cfg(test)]
    pub(crate) async fn contains_for_test(&self, reference: &MereBlobRef) -> bool {
        self.cached(reference.transport).await.unwrap().is_some()
    }

    pub async fn evict(&self, reference: &MereBlobRef) -> Result<(), String> {
        self.update(Some(reference.transport), None).await
    }

    async fn update(
        &self,
        remove: Option<[u8; 32]>,
        insert: Option<([u8; 32], Vec<u8>)>,
    ) -> Result<(), String> {
        let mut current = self.entries.lock().await;
        let mut next = VecDeque::new();
        let mut writes = Vec::new();
        let mut total = 0u64;
        for item in current.iter() {
            if Some(item.hash) == remove {
                writes.push(WriteOp::Delete {
                    key: Self::slot(item.hash),
                });
            } else {
                total = total
                    .checked_add(item.bytes)
                    .ok_or("invalid fetched cache size")?;
                next.push_back(Cached {
                    hash: item.hash,
                    bytes: item.bytes,
                });
            }
        }
        if let Some((hash, value)) = insert {
            let bytes = value.len() as u64;
            if bytes <= self.budget && !next.iter().any(|entry| entry.hash == hash) {
                total = total
                    .checked_add(bytes)
                    .ok_or("fetched cache size overflow")?;
                next.push_back(Cached { hash, bytes });
                writes.push(WriteOp::Put {
                    key: Self::slot(hash),
                    value,
                });
            }
        }
        while total > self.budget {
            let removed = next.pop_front().ok_or("invalid fetched cache accounting")?;
            total -= removed.bytes;
            writes.push(WriteOp::Delete {
                key: Self::slot(removed.hash),
            });
        }
        if !writes.is_empty() {
            writes.push(WriteOp::Put {
                key: INDEX.into(),
                value: serde_json::to_vec(&next).map_err(err)?,
            });
            self.store.apply(&writes).await.map_err(err)?;
            *current = next;
        }
        Ok(())
    }
}

fn err(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub(crate) type VaultProvider = std::sync::Arc<
    dyn Fn() -> Result<crate::retained_custody::RetainedSealing, String> + Send + Sync,
>;

#[derive(Clone)]
pub(crate) struct DomainProtection {
    pub record: MereRecord,
    pub gate: std::sync::Arc<dyn StoreCustody>,
    pub persona: WireCustody,
    pub vault: Option<VaultProvider>,
}

impl DomainProtection {
    fn ready_vault(&self) -> Result<Option<(Uuid, WireCustody)>, String> {
        self.gate.writable()?;
        match (self.record.vault, &self.vault) {
            (None, None) => Ok(None),
            (Some(id), Some(resolve)) => {
                let custody = resolve()?;
                custody.gate.writable()?;
                Ok(Some((id, WireCustody(custody.sealer))))
            },
            _ => Err("domain vault custody is unavailable".into()),
        }
    }

    pub(crate) fn writable(&self) -> Result<(), String> {
        self.ready_vault().map(|_| ())
    }

    pub(crate) fn apply(
        &self,
        purpose: &str,
        bytes: &[u8],
        sealing: bool,
    ) -> Result<Vec<u8>, String> {
        let vault = self.ready_vault()?;
        let key = format!("mere/wire/v1/{}/{purpose}", self.record.id);
        let vault_key = |id| format!("{key}/vault/{id}");
        if sealing {
            let inner = match vault {
                Some((id, vault)) => vault.seal(&vault_key(id), bytes).map_err(err)?,
                None => bytes.to_vec(),
            };
            self.persona.seal(&key, &inner).map_err(err)
        } else {
            let inner = self.persona.unseal(&key, bytes).map_err(err)?;
            match vault {
                Some((id, vault)) => vault.unseal(&vault_key(id), &inner).map_err(err),
                None => Ok(inner),
            }
        }
    }
}

pub struct DomainMedia<'a> {
    pub(crate) transferred: crate::sync::domain_graph::promotion::Bindings,
    pub(crate) sync: &'a PersonalSyncHost,
    pub(crate) cache: &'a DomainMediaCache,
    pub(crate) protection: &'a DomainProtection,
}

impl DomainMedia<'_> {
    fn available(&self) -> Result<(), String> {
        self.protection.writable()?;
        if !self.sync.seals.current_reader(&self.sync.own_root) {
            return Err("domain media requires a current personal-graph key".into());
        }
        Ok(())
    }

    /// Describe the transferred history without fetching files or treating
    /// an evictable cache entry as a durable offline promise.
    pub(crate) async fn transfer_status(&self) -> Result<Option<String>, String> {
        self.available()?;
        let mut stored = 0;
        let mut cached = 0;
        let mut remote = 0;
        let held: std::collections::BTreeSet<_> = self.cache.entries.lock().await
            .iter().map(|entry| entry.hash).collect();
        for reference in self.transferred.files() {
            if reference.origin_device == self.sync.node_id() {
                let lease = BlobLease::new(
                    self.sync.blob_scope, PERSONAL_STAGE_LEASE, origin(reference).as_bytes(),
                ).map_err(err)?;
                if self.sync.blobs.lease_hash(&lease).await.map_err(err)?
                    != Some(BlobHash::from_bytes(reference.transport))
                {
                    return Err("A transferred original is unavailable.".into());
                }
                stored += 1;
            } else if held.contains(&reference.transport) {
                cached += 1;
            } else {
                remote += 1;
            }
        }
        self.available()?;
        Ok((stored + cached + remote > 0).then(|| format!(
            "Transferred files · Stored here: {stored} · Cached: {cached} · Remote: {remote}"
        )))
    }

    pub async fn stage(&self, body: &[u8]) -> Result<MereBlobRef, String> {
        self.available()?;
        let clear = [HEADER, self.protection.record.id.0.as_bytes(), body].concat();
        let mut sealed = self
            .sync
            .seals
            .seal(&self.protection.apply("media", &clear, true)?)?;
        let ciphertext = std::mem::take(&mut sealed.ciphertext);
        let metadata = encode_cbor(&sealed).map_err(err)?;
        let length = u16::try_from(metadata.len()).map_err(err)?.to_be_bytes();
        let encoded = [length.as_slice(), &metadata, &ciphertext].concat();
        let reference = MereBlobRef {
            mere: self.protection.record.id,
            origin_device: self.sync.node_id(),
            bytes: body.len() as u64,
            content: *blake3::hash(body).as_bytes(),
            transport: *blake3::hash(&encoded).as_bytes(),
            sealed_bytes: encoded.len() as u64,
        };
        self.available()?;
        self.sync
            .pin_origin(origin(&reference), encoded)
            .await
            .map_err(err)?;
        Ok(reference)
    }

    pub async fn read(&self, reference: &MereBlobRef) -> Result<Vec<u8>, String> {
        self.available()?;
        let reference = self.transferred.resolve(reference)?;
        if reference.mere != self.protection.record.id {
            return Err("blob belongs to another mere".into());
        }
        let hash = BlobHash::from_bytes(reference.transport);
        let origin = BlobLease::new(
            self.sync.blob_scope,
            PERSONAL_STAGE_LEASE,
            origin(reference).as_bytes(),
        )
        .map_err(err)?;
        let (wire, fetched) =
            if self.sync.blobs.lease_hash(&origin).await.map_err(err)? == Some(hash) {
                (
                    self.sync.blobs.get_bytes(hash).await.map_err(err)?.to_vec(),
                    false,
                )
            } else if let Some(wire) = self.cache.cached(reference.transport).await? {
                if blake3::hash(&wire).as_bytes() == &reference.transport {
                    (wire, false)
                } else {
                    self.cache.evict(reference).await?;
                    (self.fetch(reference).await?, true)
                }
            } else {
                (self.fetch(reference).await?, true)
            };
        if wire.len() as u64 != reference.sealed_bytes
            || blake3::hash(&wire).as_bytes() != &reference.transport
        {
            return Err("domain media does not match its transport address".into());
        }
        self.available()?;
        let (length, payload) = wire
            .split_at_checked(2)
            .ok_or("short domain media header")?;
        let (metadata, ciphertext) = payload
            .split_at_checked(u16::from_be_bytes([length[0], length[1]]) as usize)
            .ok_or("short domain media metadata")?;
        let mut sealed: GroupCiphertext = decode_cbor_strict(metadata).map_err(err)?;
        if !sealed.ciphertext.is_empty() {
            return Err("invalid domain media header".into());
        }
        sealed.ciphertext = ciphertext.to_vec();
        let clear = self
            .protection
            .apply("media", &self.sync.seals.open(&sealed)?, false)?;
        let body = clear
            .strip_prefix(HEADER)
            .and_then(|v| v.strip_prefix(&reference.mere.0.as_bytes()[..]))
            .ok_or("domain media scope differs")?;
        if body.len() as u64 != reference.bytes
            || blake3::hash(body).as_bytes() != &reference.content
        {
            return Err("domain media failed content verification".into());
        }
        if fetched {
            self.cache
                .update(None, Some((reference.transport, wire)))
                .await?;
        }
        self.available()?;
        Ok(body.to_vec())
    }

    /// Drops this device's copy, and stops serving it when this device staged it.
    pub async fn withdraw(&self, reference: &MereBlobRef) -> Result<(), String> {
        self.available()?;
        let reference = self.transferred.resolve(reference)?;
        if reference.mere != self.protection.record.id {
            return Err("blob belongs to another mere".into());
        }
        if reference.origin_device == self.sync.node_id() {
            let lease = BlobLease::new(
                self.sync.blob_scope,
                PERSONAL_STAGE_LEASE,
                origin(reference).as_bytes(),
            )
            .map_err(err)?;
            self.sync.blobs.release_lease(&lease).await.map_err(err)?;
            let hash = BlobHash::from_bytes(reference.transport);
            self.sync.blob_authority.release(self.sync.blob_scope, &hash);
        }
        self.cache.evict(reference).await
    }

    async fn fetch(&self, reference: &MereBlobRef) -> Result<Vec<u8>, String> {
        let hash = BlobHash::from_bytes(reference.transport);
        let holders = [reference.origin_device];
        let mut last = "the origin device is unavailable or no longer paired".to_owned();
        let scratch = self.sync.blobs();
        let _hold = scratch
            .store()
            .tags()
            .temp_tag((hash.into(), Default::default()))
            .await
            .map_err(err)?;
        for node in holders {
            let peer = PeerID::from_bytes(&node).map_err(err)?;
            if !self.sync.is_paired(&peer).await {
                continue;
            }
            match scratch
                .fetch_from(self.sync.network.carrier().as_ref(), peer, hash)
                .await
            {
                Ok(()) => {
                    let (_, size) = scratch.read_range(hash, 0, 0).await.map_err(err)?;
                    if size != reference.sealed_bytes {
                        return Err("unexpected domain blob size".into());
                    }
                    return Ok(scratch.get_bytes(hash).await.map_err(err)?.to_vec());
                },
                Err(error) => last = error.to_string(),
            }
        }
        Err(last)
    }
}
