use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use muniment::MemoryBackend;
use release_gateway::Shelf;
use serde::{Deserialize, Serialize};
use site_model::PublishedSnapshotV1;
use site_model::published_pages::{
    PageKeeperV1, PageRouteName, PendingKeeperOpV1, PublishedPageAddressV1, PublishedPageStateV1,
};

use super::routes::ActiveRoute;
use crate::resident_releases::Journal;

pub(super) const RECORD_FILE: &str = "page.json";
pub(super) const RETIRED_FILE: &str = "retired_keepers.json";
pub(super) const PROVENANCE_SOURCE: &str = "djinn/published-page";
pub(super) const SHARED_ONION_NAME: &str = "published-pages-shared";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct PageRecordV1 {
    pub version: u8,
    pub id: String,
    pub title: String,
    pub keeper: PageKeeperV1,
    pub routes: Vec<PageRouteName>,
    pub running: bool,
    pub resume_on_restart: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_keeper: Option<PendingKeeperOpV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unreachable_since_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remote_addresses: Vec<PublishedPageAddressV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_state: Option<PublishedPageStateV1>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct RetiredKeeperWork {
    pub node_id: String,
    pub page_id: String,
}

pub(super) struct StoredPage {
    pub record: PageRecordV1,
    pub journal: Journal,
    pub shelf: Arc<Shelf<MemoryBackend>>,
    pub active: BTreeMap<PageRouteName, ActiveRoute>,
    pub verification_error: Option<String>,
}

pub(super) async fn stop_active(active: &mut BTreeMap<PageRouteName, ActiveRoute>) {
    for (_, route) in std::mem::take(active) {
        route.stop().await;
    }
}

pub(super) async fn open_and_shelve(
    folder: &Path,
    shelf: &Arc<Shelf<MemoryBackend>>,
) -> (Journal, Option<String>) {
    match Journal::open(folder.to_path_buf()) {
        Ok(journal) => {
            let err = shelve_journal(&journal, shelf).await;
            (journal, err)
        }
        Err(error) => {
            let empty = Journal {
                root: folder.to_path_buf(),
                log: None,
                chain: None,
                snapshot: None,
            };
            (empty, Some(error))
        }
    }
}

pub(super) async fn shelve_journal(
    journal: &Journal,
    shelf: &Arc<Shelf<MemoryBackend>>,
) -> Option<String> {
    let (Some(log), Some(editions), Some(snapshot)) = (
        journal.log,
        journal.encoded_editions(),
        journal.snapshot.as_ref(),
    ) else {
        return Some("published page is missing its signed release".into());
    };
    let decoded = match PublishedSnapshotV1::decode(snapshot.bytes()) {
        Ok(s) => s,
        Err(error) => return Some(error),
    };
    if let Err(error) = validate_public_snapshot(&decoded) {
        return Some(error);
    }
    shelf
        .put(log, editions, snapshot.bytes().to_vec(), now_ms())
        .await
        .err()
        .map(|error| error.to_string())
}

pub(super) fn validate_public_snapshot(snapshot: &PublishedSnapshotV1) -> Result<(), String> {
    if snapshot.pages.len() != 1 {
        return Err("Published page snapshot must contain a single page".into());
    }
    for page in snapshot.pages.values() {
        if !page.metadata.author.is_empty()
            || !page.metadata.published.is_empty()
            || !page.metadata.modified.is_empty()
        {
            return Err(
                "Published page metadata must leave author, published, and modified empty".into(),
            );
        }
    }
    Ok(())
}

pub(super) fn onion_nickname(slot_key: &str) -> String {
    format!("page-{}", slot_key.to_ascii_lowercase())
}

pub(super) fn mint_page_id() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
    let mut out = String::with_capacity(34);
    out.push_str("p_");
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    Ok(out)
}

pub(super) fn save_record(folder: &Path, record: &PageRecordV1) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let bytes = serde_json::to_vec_pretty(record).map_err(|error| error.to_string())?;
    atomic_write(&folder.join(RECORD_FILE), &bytes)
}

pub(super) fn load_retired(path: &Path) -> Result<Vec<RetiredKeeperWork>, String> {
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    serde_json::from_slice(&bytes).map_err(|error| error.to_string())
}

pub(super) fn save_retired(path: &Path, retired: &[RetiredKeeperWork]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(retired).map_err(|error| error.to_string())?;
    atomic_write(path, &bytes)
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write as _;
    let temp = path.with_extension("tmp");
    let mut file = std::fs::File::create(&temp).map_err(|error| error.to_string())?;
    file.write_all(bytes).map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    drop(file);
    std::fs::rename(&temp, path).map_err(|error| error.to_string())
}

pub(super) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}
