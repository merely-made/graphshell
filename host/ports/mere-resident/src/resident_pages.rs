use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use dramatis_resident::custody_host::ResidentCustody;
use serde::{Deserialize, Serialize};
use stickleback::edition::SigningKey;

use crate::resident_holder::I2pRouter;
use crate::resident_releases::ReleaseKeys;

mod endpoint;
mod keeper;
#[cfg(test)]
mod paired_tests;
mod routes;
mod service;
mod service_keeper;
mod storage;

pub use endpoint::PublishedPagesEndpoint;
pub use keeper::{KEEPER_ALPN, receive_paired_pages, spawn_keeper_sync};
#[cfg(any(test, feature = "test-fixtures"))]
pub use routes::TorFixture;
pub use routes::TorProvider;
pub use service::PublishedPagesService;

pub const KEY_OWNER: &str = "mere-resident/published-page-log";
pub const MISSING_TOR_FEATURE: &str = "this build has no Tor; build it with the `tor` feature";
pub const VAULT_LOCKED_MESSAGE: &str =
    "The vault is locked. Unlock Djinn to publish or update a page; pages already up keep serving.";

pub type I2pOpener = Arc<dyn Fn() -> Result<I2pRouter, String> + Send + Sync>;

const fn default_accept_paired() -> bool {
    true
}

const fn default_max_keeper_pages() -> usize {
    64
}

const fn default_max_keeper_page_bytes() -> u64 {
    64 * 1024 * 1024
}

#[allow(clippy::trivially_copy_pass_by_ref)]
const fn is_true(value: &bool) -> bool {
    *value
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct PublishedPagesSettings {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shared_address: bool,
    #[serde(default = "default_accept_paired", skip_serializing_if = "is_true")]
    pub accept_paired: bool,
    #[serde(default = "default_max_keeper_pages")]
    pub max_keeper_pages: usize,
    #[serde(default = "default_max_keeper_page_bytes")]
    pub max_keeper_page_bytes: u64,
}

impl Default for PublishedPagesSettings {
    fn default() -> Self {
        Self {
            shared_address: false,
            accept_paired: default_accept_paired(),
            max_keeper_pages: default_max_keeper_pages(),
            max_keeper_page_bytes: default_max_keeper_page_bytes(),
        }
    }
}

impl PublishedPagesSettings {
    #[must_use]
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.accept_paired && (self.max_keeper_pages == 0 || self.max_keeper_pages > 1024) {
            return Err("published_pages.max_keeper_pages must be between 1 and 1024".into());
        }
        if self.accept_paired
            && (self.max_keeper_page_bytes == 0
                || self.max_keeper_page_bytes > 256 * 1024 * 1024)
        {
            return Err(
                "published_pages.max_keeper_page_bytes must be between 1 B and 256 MiB".into(),
            );
        }
        Ok(())
    }
}

pub trait PageKeys: Send + Sync {
    fn is_locked(&self) -> bool;
    fn release_keys(&self) -> Arc<dyn ReleaseKeys>;
}

pub struct CustodyPageKeys(pub Arc<dyn ResidentCustody>);

struct CustodyPageReleaseKeys(Arc<dyn ResidentCustody>);

impl ReleaseKeys for CustodyPageReleaseKeys {
    fn create(&self) -> Result<[u8; 32], String> {
        if self.0.is_locked() {
            return Err(VAULT_LOCKED_MESSAGE.into());
        }
        self.0
            .unassociated_key(KEY_OWNER)
            .map_err(|refusal| map_custody_refusal(&format!("{refusal:?}")))
    }

    fn sign(&self, log: [u8; 32], message: &[u8]) -> Result<[u8; 64], String> {
        if self.0.is_locked() {
            return Err(VAULT_LOCKED_MESSAGE.into());
        }
        self.0
            .unassociated_sign(KEY_OWNER, log, message)
            .map_err(|refusal| map_custody_refusal(&format!("{refusal:?}")))
    }
}

fn map_custody_refusal(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("locked") {
        VAULT_LOCKED_MESSAGE.into()
    } else {
        raw.to_owned()
    }
}

impl PageKeys for CustodyPageKeys {
    fn is_locked(&self) -> bool {
        self.0.is_locked()
    }

    fn release_keys(&self) -> Arc<dyn ReleaseKeys> {
        Arc::new(CustodyPageReleaseKeys(Arc::clone(&self.0)))
    }
}

#[derive(Clone, Default)]
pub struct MemoryPageKeys {
    locked: Arc<AtomicBool>,
    signers: Arc<Mutex<BTreeMap<[u8; 32], SigningKey>>>,
}

impl MemoryPageKeys {
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    pub fn set_locked(&self, locked: bool) {
        self.locked.store(locked, Ordering::SeqCst);
    }
}

impl ReleaseKeys for MemoryPageKeys {
    fn create(&self) -> Result<[u8; 32], String> {
        if self.locked.load(Ordering::SeqCst) {
            return Err(VAULT_LOCKED_MESSAGE.into());
        }
        let signer = SigningKey::generate();
        let public = *signer.verifying_key().as_bytes();
        self.signers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(public, signer);
        Ok(public)
    }

    fn sign(&self, log: [u8; 32], message: &[u8]) -> Result<[u8; 64], String> {
        if self.locked.load(Ordering::SeqCst) {
            return Err(VAULT_LOCKED_MESSAGE.into());
        }
        let signers = self
            .signers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let signer = signers
            .get(&log)
            .ok_or_else(|| "release log signing key is not in memory".to_string())?;
        Ok(signer.sign(message).to_bytes())
    }
}

impl PageKeys for MemoryPageKeys {
    fn is_locked(&self) -> bool {
        self.locked.load(Ordering::SeqCst)
    }

    fn release_keys(&self) -> Arc<dyn ReleaseKeys> {
        Arc::new(self.clone())
    }
}
