use std::io;
use std::path::Path;
use std::sync::Arc;

use netfetcher::{DiskHttpCache, HttpCache as _, SavedAltSvc};

use super::{Stores, session_stores};

pub struct PageCache {
    responses: Arc<DiskHttpCache>,
    offers: Arc<SavedAltSvc>,
}

impl PageCache {
    pub const DEFAULT_LIMIT: u64 = DiskHttpCache::DEFAULT_LIMIT;

    pub fn open(folder: &Path, limit: u64) -> io::Result<Self> {
        Ok(Self {
            responses: Arc::new(DiskHttpCache::open(folder.join("responses"), limit)?),
            offers: Arc::new(SavedAltSvc::open(folder.join("offers"))),
        })
    }

    pub fn stores(&self) -> Stores {
        Stores {
            cache: self.responses.clone(),
            alt_svc: self.offers.clone(),
            ..session_stores().clone()
        }
    }

    pub fn set_limit(&self, limit: u64) {
        self.responses.set_limit(limit);
    }

    pub fn bytes(&self) -> u64 {
        self.responses.bytes()
    }

    pub fn save(&self) -> io::Result<()> {
        self.responses.flush();
        self.offers.save()
    }
}

#[cfg(test)]
#[path = "page_cache_tests.rs"]
mod tests;
