// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Djinn-owned physical blob custody.
//!
//! Personal graph transfers and an application's evidence have distinct domain
//! leases and serving authority, but they borrow one iroh store from the
//! process owner. An old per-lane store that was never copied in is refused
//! by name and left as it is (long-runs D88); one copied before carries a
//! marker. A lane names its own legacy lease namespace and passes it in
//! (cycle breaks D14 (f)): this file names no application.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use transport::{BlobReadAuthorizer, BlobScope, BlobStore};

use crate::settings::{ResidentContentSettings, hex32, parse_hex32};

/// Lease namespace for personal-graph bytes staged on this device.
pub const PERSONAL_STAGE_LEASE: &str = "graphshell.transfer";
/// Lease namespace for personal-graph bytes fetched from a sibling.
pub const PERSONAL_FETCH_LEASE: &str = "graphshell.fetch";
/// Namespace the old per-graph blob store's bytes were copied in under.
pub const LEGACY_PERSONAL_LEASE: &str = "legacy.personal";

/// The form of a per-lane blob store never copied into resident custody.
pub const STORE_BEFORE_CUSTODY: &str = "a per-lane blob store before resident custody";

/// The owner a scope has when the resident itself uses it. A door
/// application can never claim such a scope.
pub const RESIDENT_SCOPE_OWNER: &str = "resident";

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
struct ScopeOwners {
    schema: String,
    /// Scope (hex) to the application that owns it.
    owners: BTreeMap<String, String>,
}

/// The device host's single physical iroh store and serving authorizer.
#[derive(Clone)]
pub struct ResidentBlobCustody {
    domain_cache:
        Arc<tokio::sync::OnceCell<crate::sync::personal_sync_host::domain_media::DomainMediaCache>>,
    domain_cache_path: PathBuf,
    domain_cache_bytes: u64,
    root: PathBuf,
    migration_root: PathBuf,
    owners_path: PathBuf,
    owners: Arc<Mutex<ScopeOwners>>,
    blobs: Arc<BlobStore>,
    readers: BlobReadAuthorizer,
}

impl ResidentBlobCustody {
    /// Open the resident store and re-use it for every composed content lane.
    pub async fn open(
        data_root: &Path,
        settings: &ResidentContentSettings,
    ) -> Result<Self, String> {
        if settings.gc_interval_seconds == 0 {
            return Err("resident content gc_interval_seconds must be greater than zero".into());
        }
        let content_root = data_root.join("content");
        let root = settings
            .root
            .clone()
            .unwrap_or_else(|| content_root.join("blobs"));
        let blobs =
            BlobStore::open_collecting(&root, Duration::from_secs(settings.gc_interval_seconds))
                .await
                .map_err(|error| format!("could not open resident blob store: {error}"))?;
        let owners_path = content_root.join("scope-owners.json");
        let owners = load_owners(&owners_path)?;
        Ok(Self {
            domain_cache: Default::default(),
            domain_cache_path: content_root.join("domain-media.redb"),
            domain_cache_bytes: settings.domain_cache_bytes,
            root,
            migration_root: content_root.join("migrations"),
            owners_path,
            owners: Arc::new(Mutex::new(owners)),
            blobs: Arc::new(blobs),
            readers: BlobReadAuthorizer::new(),
        })
    }

    /// All meres share this device's fetched-media budget.
    pub async fn domain_media_cache(
        &self,
    ) -> Result<&crate::sync::personal_sync_host::domain_media::DomainMediaCache, String> {
        self.domain_cache
            .get_or_try_init(|| async {
                if let Some(dir) = self.domain_cache_path.parent() {
                    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                }
                crate::sync::personal_sync_host::domain_media::DomainMediaCache::open(
                    &self.domain_cache_path,
                    self.domain_cache_bytes,
                )
                .await
            })
            .await
    }

    /// Record that `owner` holds `scope`, for the blob door route. The first
    /// claimant keeps it; another application naming it is refused with the
    /// owner named. A repeat claim by the owner is a no-op. The record is
    /// durable, so a restart does not hand a scope to whoever connects first.
    pub fn claim_scope(&self, scope: BlobScope, owner: &str) -> Result<(), String> {
        let key = hex32(&scope.to_bytes());
        let mut owners = self.owners.lock().map_err(|_| "scope owners poisoned".to_string())?;
        match owners.owners.get(&key) {
            Some(held) if held == owner => return Ok(()),
            Some(held) => {
                return Err(format!("scope {key} is held by {held}, not {owner}"));
            },
            None => {},
        }
        let mut next = owners.clone();
        next.owners.insert(key, owner.to_string());
        save_owners(&self.owners_path, &next)?;
        *owners = next;
        Ok(())
    }

    /// Mark `scope` as the resident's own, whatever an application had claimed:
    /// the resident's in-process lanes always win a scope, and the application
    /// then finds its calls refused.
    pub fn reserve_scope(&self, scope: BlobScope) -> Result<(), String> {
        let key = hex32(&scope.to_bytes());
        let mut owners = self.owners.lock().map_err(|_| "scope owners poisoned".to_string())?;
        if owners.owners.get(&key).is_some_and(|held| held == RESIDENT_SCOPE_OWNER) {
            return Ok(());
        }
        let mut next = owners.clone();
        next.owners.insert(key, RESIDENT_SCOPE_OWNER.to_string());
        save_owners(&self.owners_path, &next)?;
        *owners = next;
        Ok(())
    }

    /// Who holds `scope`, if anyone has claimed it.
    pub fn scope_owner(&self, scope: BlobScope) -> Option<String> {
        let owners = self.owners.lock().ok()?;
        owners.owners.get(&hex32(&scope.to_bytes())).cloned()
    }

    /// Every scope `owner` holds.
    pub fn scopes_of(&self, owner: &str) -> Vec<BlobScope> {
        let Ok(owners) = self.owners.lock() else {
            return Vec::new();
        };
        owners
            .owners
            .iter()
            .filter(|(_, held)| held.as_str() == owner)
            .filter_map(|(key, _)| parse_hex32(key).ok().map(BlobScope::new))
            .collect()
    }

    /// Withdraw `owner`'s serving authority: no reader of any scope it holds
    /// may fetch anything, and every hash is unretained. Leases and the owner
    /// record stay, so nothing is deleted; the owner re-binds its scopes to
    /// serve again. Returns the hashes unretained.
    pub async fn withdraw_serving(&self, owner: &str) -> Result<usize, String> {
        let mut released = 0;
        for scope in self.scopes_of(owner) {
            self.readers.replace_readers(scope, std::iter::empty());
            let hashes = self
                .blobs
                .leased_hashes(scope)
                .await
                .map_err(|error| format!("could not read resident blob leases: {error}"))?;
            for hash in hashes {
                if self.readers.release(scope, &hash) {
                    released += 1;
                }
            }
        }
        Ok(released)
    }

    pub fn blobs(&self) -> Arc<BlobStore> {
        Arc::clone(&self.blobs)
    }

    pub fn authorizer(&self) -> BlobReadAuthorizer {
        self.readers.clone()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Rebuild in-memory serving custody from durable leases after restart.
    pub async fn bind_scope(&self, scope: BlobScope) -> Result<usize, String> {
        let hashes = self
            .blobs
            .leased_hashes(scope)
            .await
            .map_err(|error| format!("could not read resident blob leases: {error}"))?;
        for hash in &hashes {
            self.readers.retain(scope, *hash);
        }
        Ok(hashes.len())
    }

    /// Refuse `source`, an old lane store, by name when it was never copied
    /// in: no marker for it under `scope` and `namespace`. An absent source,
    /// the shared root itself, or a copied one passes; nothing is written.
    pub fn refuse_uncopied_store(
        &self,
        source: &Path,
        scope: BlobScope,
        namespace: &str,
    ) -> Result<(), String> {
        if !source.exists() || same_path(source, &self.root)? {
            return Ok(());
        }
        let marker = self.marker_path(&normalized_path(source)?, scope, namespace);
        if marker.exists() {
            return Ok(());
        }
        Err(format!(
            "{} is in an old form this build does not read ({STORE_BEFORE_CUSTODY}); \
             it is left as it is",
            source.display()
        ))
    }

    fn marker_path(&self, source: &str, scope: BlobScope, namespace: &str) -> PathBuf {
        let source_hash = blake3::hash(source.as_bytes()).to_hex().to_string();
        let namespace = namespace.replace('.', "-");
        self.migration_root.join(format!(
            "{}-{namespace}-{}.json",
            hex32(&scope.to_bytes()),
            &source_hash[..16]
        ))
    }

    /// Flush and shut down the physical store after every borrower is gone.
    pub async fn shutdown(self) -> Result<(), String> {
        let blobs = Arc::try_unwrap(self.blobs)
            .map_err(|_| "resident blob store still has active borrowers".to_string())?;
        blobs
            .shutdown()
            .await
            .map_err(|error| format!("could not shut down resident blob store: {error}"))
    }
}

fn load_owners(path: &Path) -> Result<ScopeOwners, String> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|error| format!("could not decode blob scope owners: {error}")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(ScopeOwners {
            schema: "mere.graphshell/blob-scope-owners/v1".into(),
            owners: BTreeMap::new(),
        }),
        Err(error) => Err(format!("could not read blob scope owners: {error}")),
    }
}

fn save_owners(path: &Path, owners: &ScopeOwners) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("could not create blob content directory: {error}"))?;
    }
    let mut bytes = serde_json::to_vec_pretty(owners)
        .map_err(|error| format!("could not encode blob scope owners: {error}"))?;
    bytes.push(b'\n');
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, bytes)
        .map_err(|error| format!("could not write blob scope owners: {error}"))?;
    std::fs::rename(&temporary, path)
        .map_err(|error| format!("could not install blob scope owners: {error}"))
}

fn normalized_path(path: &Path) -> Result<String, String> {
    std::fs::canonicalize(path)
        .map(|path| path.display().to_string())
        .map_err(|error| format!("could not resolve blob store {}: {error}", path.display()))
}

fn same_path(left: &Path, right: &Path) -> Result<bool, String> {
    Ok(normalized_path(left)?.eq_ignore_ascii_case(&normalized_path(right)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn custody(data: &Path) -> ResidentBlobCustody {
        ResidentBlobCustody::open(data, &ResidentContentSettings::default())
            .await
            .unwrap()
    }

    /// Long-runs D88 (B-G5): a lane store never copied in, once copied on
    /// open, is refused by name and left as it is; a marked one, an absent
    /// one and the shared root pass.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn an_uncopied_lane_store_is_refused_by_name() {
        let temp = tempfile::tempdir().unwrap();
        let legacy_root = temp.path().join("old.blobs");
        let legacy = BlobStore::open(&legacy_root).await.unwrap();
        legacy
            .put_bytes_named(b"first legacy blob".to_vec(), b"old/first")
            .await
            .unwrap();
        legacy.shutdown().await.unwrap();
        let scope = BlobScope::new([0x81; 32]);
        let custody = custody(&temp.path().join("data")).await;

        let error = custody
            .refuse_uncopied_store(&legacy_root, scope, LEGACY_PERSONAL_LEASE)
            .unwrap_err();
        assert_eq!(
            error,
            format!(
                "{} is in an old form this build does not read ({STORE_BEFORE_CUSTODY}); \
                 it is left as it is",
                legacy_root.display()
            )
        );
        assert!(custody.blobs().leased_hashes(scope).await.unwrap().is_empty());
        assert!(!custody.migration_root.exists(), "nothing is written");

        let marker = custody.marker_path(
            &normalized_path(&legacy_root).unwrap(),
            scope,
            LEGACY_PERSONAL_LEASE,
        );
        std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
        std::fs::write(&marker, b"{}").unwrap();
        custody
            .refuse_uncopied_store(&legacy_root, scope, LEGACY_PERSONAL_LEASE)
            .unwrap();
        let other = BlobScope::new([0x82; 32]);
        assert!(
            custody
                .refuse_uncopied_store(&legacy_root, other, LEGACY_PERSONAL_LEASE)
                .is_err(),
            "a marker is per scope"
        );
        custody
            .refuse_uncopied_store(&temp.path().join("missing"), scope, "legacy.evidence")
            .unwrap();
        let root = custody.root().to_path_buf();
        custody
            .refuse_uncopied_store(&root, scope, LEGACY_PERSONAL_LEASE)
            .unwrap();
        drop(custody.blobs());
        custody.shutdown().await.unwrap();
    }
}
