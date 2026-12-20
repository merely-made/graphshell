use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use transport::{BlobHash, BlobLease, BlobReadAuthorizer, BlobScope, BlobStore};

use crate::settings::{ResidentContentSettings, hex32, parse_hex32};

pub const PERSONAL_STAGE_LEASE: &str = "graphshell.transfer";
pub const PERSONAL_FETCH_LEASE: &str = "graphshell.fetch";
pub const LEGACY_PERSONAL_LEASE: &str = "legacy.personal";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LegacyBlobMigration {
    SourceAbsent,
    AlreadyShared,
    AlreadyComplete { blobs: usize },
    Copied { blobs: usize },
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
struct MigrationMarker {
    schema: String,
    source: String,
    scope: String,
    namespace: String,
    hashes: Vec<String>,
}

pub const RESIDENT_SCOPE_OWNER: &str = "resident";

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
struct ScopeOwners {
    schema: String,
    owners: BTreeMap<String, String>,
}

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

    pub fn scope_owner(&self, scope: BlobScope) -> Option<String> {
        let owners = self.owners.lock().ok()?;
        owners.owners.get(&hex32(&scope.to_bytes())).cloned()
    }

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

    pub async fn migrate_legacy_store(
        &self,
        source: &Path,
        scope: BlobScope,
        namespace: &str,
    ) -> Result<LegacyBlobMigration, String> {
        if !source.exists() {
            return Ok(LegacyBlobMigration::SourceAbsent);
        }
        if same_path(source, &self.root)? {
            return Ok(LegacyBlobMigration::AlreadyShared);
        }
        std::fs::create_dir_all(&self.migration_root)
            .map_err(|error| format!("could not create blob migration directory: {error}"))?;
        let source_name = normalized_path(source)?;
        let marker_path = self.marker_path(&source_name, scope, namespace);
        if marker_path.exists() {
            let marker = load_marker(&marker_path)?;
            self.verify_marker(&marker, &source_name, scope, namespace)
                .await?;
            return Ok(LegacyBlobMigration::AlreadyComplete {
                blobs: marker.hashes.len(),
            });
        }

        let legacy = BlobStore::open(source)
            .await
            .map_err(|error| format!("could not open legacy blob store: {error}"))?;
        let hashes = legacy
            .retained_hashes()
            .await
            .map_err(|error| format!("could not list legacy blob store: {error}"))?;
        let mut copied = Vec::with_capacity(hashes.len());
        for hash in hashes {
            let bytes = legacy.get_bytes(hash).await.map_err(|error| {
                format!(
                    "could not read legacy blob {}: {error}",
                    hex32(hash.as_bytes())
                )
            })?;
            let lease = BlobLease::new(scope, namespace, hash.as_bytes())
                .map_err(|error| format!("could not name imported blob lease: {error}"))?;
            let installed = self
                .blobs
                .put_bytes_leased(bytes, &lease)
                .await
                .map_err(|error| format!("could not import legacy blob: {error}"))?;
            if installed != hash {
                return Err(format!(
                    "legacy blob {} changed digest while importing",
                    hex32(hash.as_bytes())
                ));
            }
            copied.push(hash);
        }
        self.blobs
            .flush()
            .await
            .map_err(|error| format!("could not flush imported blobs: {error}"))?;
        legacy
            .shutdown()
            .await
            .map_err(|error| format!("could not close legacy blob store: {error}"))?;

        let marker = MigrationMarker {
            schema: "mere.graphshell/blob-migration/v1".into(),
            source: source_name,
            scope: hex32(&scope.to_bytes()),
            namespace: namespace.into(),
            hashes: copied.iter().map(|hash| hex32(hash.as_bytes())).collect(),
        };
        save_marker(&marker_path, &marker)?;
        self.bind_scope(scope).await?;
        Ok(LegacyBlobMigration::Copied {
            blobs: copied.len(),
        })
    }

    async fn verify_marker(
        &self,
        marker: &MigrationMarker,
        source: &str,
        scope: BlobScope,
        namespace: &str,
    ) -> Result<(), String> {
        if marker.schema != "mere.graphshell/blob-migration/v1"
            || marker.source != source
            || marker.scope != hex32(&scope.to_bytes())
            || marker.namespace != namespace
        {
            return Err(
                "resident blob migration marker does not match its source and scope".into(),
            );
        }
        for value in &marker.hashes {
            let hash = BlobHash::from_bytes(
                parse_hex32(value).map_err(|error| format!("migration marker hash: {error}"))?,
            );
            let lease = BlobLease::new(scope, namespace, hash.as_bytes())
                .map_err(|error| format!("could not name imported blob lease: {error}"))?;
            if self
                .blobs
                .lease_hash(&lease)
                .await
                .map_err(|error| format!("could not verify imported blob lease: {error}"))?
                != Some(hash)
            {
                return Err(format!(
                    "resident blob migration marker claims a missing lease for {value}"
                ));
            }
            let bytes = self
                .blobs
                .get_bytes(hash)
                .await
                .map_err(|error| format!("could not verify imported blob {value}: {error}"))?;
            if blake3::hash(&bytes).as_bytes() != hash.as_bytes() {
                return Err(format!(
                    "resident blob migration marker claims corrupt blob {value}"
                ));
            }
            self.readers.retain(scope, hash);
        }
        Ok(())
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

fn load_marker(path: &Path) -> Result<MigrationMarker, String> {
    let bytes = std::fs::read(path)
        .map_err(|error| format!("could not read blob migration marker: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("could not decode blob migration marker: {error}"))
}

fn save_marker(path: &Path, marker: &MigrationMarker) -> Result<(), String> {
    let mut bytes = serde_json::to_vec_pretty(marker)
        .map_err(|error| format!("could not encode blob migration marker: {error}"))?;
    bytes.push(b'\n');
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, bytes)
        .map_err(|error| format!("could not write blob migration marker: {error}"))?;
    std::fs::rename(&temporary, path)
        .map_err(|error| format!("could not install blob migration marker: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn migration_is_verified_restart_safe_and_idempotent() {
        let temp = tempfile::tempdir().unwrap();
        let legacy_root = temp.path().join("old.blobs");
        let legacy = BlobStore::open(&legacy_root).await.unwrap();
        let first = legacy
            .put_bytes_named(b"first legacy blob".to_vec(), b"old/first")
            .await
            .unwrap();
        let second = legacy
            .put_bytes_named(b"second legacy blob".to_vec(), b"old/second")
            .await
            .unwrap();
        legacy.shutdown().await.unwrap();
        let mut expected = vec![first, second];
        expected.sort_unstable();

        let scope = BlobScope::new([0x81; 32]);
        let custody = ResidentBlobCustody::open(
            &temp.path().join("data"),
            &ResidentContentSettings {
                gc_interval_seconds: 60,
                ..ResidentContentSettings::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(
            custody
                .migrate_legacy_store(&legacy_root, scope, LEGACY_PERSONAL_LEASE)
                .await
                .unwrap(),
            LegacyBlobMigration::Copied { blobs: 2 }
        );
        assert_eq!(
            custody.blobs().leased_hashes(scope).await.unwrap(),
            expected
        );

        let marker = custody.marker_path(
            &normalized_path(&legacy_root).unwrap(),
            scope,
            LEGACY_PERSONAL_LEASE,
        );
        std::fs::remove_file(marker).unwrap();
        assert_eq!(
            custody
                .migrate_legacy_store(&legacy_root, scope, LEGACY_PERSONAL_LEASE)
                .await
                .unwrap(),
            LegacyBlobMigration::Copied { blobs: 2 }
        );
        assert_eq!(
            custody
                .migrate_legacy_store(&legacy_root, scope, LEGACY_PERSONAL_LEASE)
                .await
                .unwrap(),
            LegacyBlobMigration::AlreadyComplete { blobs: 2 }
        );
        drop(custody.blobs());
        custody.shutdown().await.unwrap();

        let reopened = ResidentBlobCustody::open(
            &temp.path().join("data"),
            &ResidentContentSettings {
                gc_interval_seconds: 60,
                ..ResidentContentSettings::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(reopened.bind_scope(scope).await.unwrap(), 2);
        assert_eq!(
            reopened.blobs().leased_hashes(scope).await.unwrap(),
            expected
        );
        drop(reopened.blobs());
        reopened.shutdown().await.unwrap();
    }

    #[tokio::test]
    async fn absent_source_does_not_claim_completion() {
        let temp = tempfile::tempdir().unwrap();
        let custody = ResidentBlobCustody::open(
            &temp.path().join("data"),
            &ResidentContentSettings::default(),
        )
        .await
        .unwrap();
        assert_eq!(
            custody
                .migrate_legacy_store(
                    &temp.path().join("missing"),
                    BlobScope::new([0x91; 32]),
                    "legacy.evidence",
                )
                .await
                .unwrap(),
            LegacyBlobMigration::SourceAbsent
        );
        assert!(!custody.migration_root.exists());
        custody.shutdown().await.unwrap();
    }
}
