use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use murm_holder::{Replication, ReplicationStatus};
use site_model::MAX_ENCODED_SNAPSHOT_BYTES;
use stickleback::edition::{
    ContentRef, EditionBody, EditionChain, EditionId, EditionKind, EditionLimits, EditionWriter,
    Provenance, decode_evidence, encode_evidence, verify_edition_chain,
};
use stickleback::{SigningRefusal, WriterKey};
use transport::content::HeldContent;

use super::carriers::PlannedHolder;
use super::{MAX_HINTS, ReleaseKeys, ReleaseStatus};

const LOG: &str = "log.key";
const EDITIONS: &str = "editions.bin";
const SNAPSHOT: &str = "snapshot.json";

struct LogKey {
    keys: Arc<dyn ReleaseKeys>,
    log: [u8; 32],
}

impl WriterKey for LogKey {
    fn public_key(&self) -> [u8; 32] {
        self.log
    }

    fn sign(&self, bytes: &[u8]) -> Result<[u8; 64], SigningRefusal> {
        self.keys
            .sign(self.log, bytes)
            .map_err(SigningRefusal::Refused)
    }
}

pub(crate) struct Journal {
    pub(crate) root: PathBuf,
    pub(crate) log: Option<[u8; 32]>,
    pub(crate) chain: Option<EditionChain>,
    pub(crate) snapshot: Option<Arc<HeldContent>>,
}

impl Journal {
    pub fn open(root: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        let log = match read(&root.join(LOG), 64)? {
            Some(text) => {
                let text = String::from_utf8(text).map_err(|error| error.to_string())?;
                Some(crate::settings::parse_hex32(&text).map_err(|error| error.to_string())?)
            },
            None => None,
        };
        let limits = EditionLimits::default();
        let chain = match (log, read(&root.join(EDITIONS), u64::MAX)?) {
            (Some(log), Some(evidence)) => {
                let editions = decode_evidence(&evidence, limits).map_err(|e| e.to_string())?;
                Some(verify_edition_chain(&log, &editions, limits).map_err(|e| e.to_string())?)
            },
            (None, Some(_)) => return Err("the release log has editions but no key".into()),
            (_, None) => None,
        };
        let snapshot = read(&root.join(SNAPSHOT), MAX_ENCODED_SNAPSHOT_BYTES as u64)?
            .map(|bytes| Arc::new(HeldContent::new(bytes)));
        Ok(Self {
            root,
            log,
            chain,
            snapshot,
        })
    }

    pub fn keep(&mut self, snapshot: &[u8]) -> Result<(), String> {
        let content = HeldContent::new(snapshot);
        if (self.snapshot.as_ref()).is_some_and(|held| held.digest() == content.digest()) {
            return Ok(());
        }
        write(&self.root.join(SNAPSHOT), snapshot)?;
        self.snapshot = Some(Arc::new(content));
        Ok(())
    }

    pub fn signed(&self) -> bool {
        let Some(snapshot) = &self.snapshot else {
            return true;
        };
        (self.chain.as_ref())
            .is_some_and(|chain| chain.head().body.content.digest() == snapshot.digest())
    }

    pub(super) fn sign(
        &mut self,
        keys: &Arc<dyn ReleaseKeys>,
        holders: &[PlannedHolder],
    ) -> Result<(), String> {
        let hints = holders
            .iter()
            .take(MAX_HINTS)
            .map(PlannedHolder::hint)
            .collect();
        self.sign_with_provenance(keys, "djinn/published-site", hints)
    }

    pub(crate) fn sign_with_provenance(
        &mut self,
        keys: &Arc<dyn ReleaseKeys>,
        source: &str,
        hints: Vec<String>,
    ) -> Result<(), String> {
        let Some(snapshot) = &self.snapshot else {
            return Ok(());
        };
        let log = match self.log {
            Some(log) => log,
            None => {
                let log = keys.create()?;
                write(&self.root.join(LOG), crate::settings::hex32(&log).as_bytes())?;
                self.log = Some(log);
                log
            },
        };
        let key = Box::new(LogKey {
            keys: keys.clone(),
            log,
        });
        let mut writer = match &self.chain {
            Some(chain) => {
                EditionWriter::resume_elsewhere(key, chain).map_err(|error| error.to_string())?
            },
            None => EditionWriter::elsewhere(key),
        };
        let edition = writer
            .append(&EditionBody {
                kind: EditionKind::Site,
                content: ContentRef::Snapshot {
                    digest: EditionId(snapshot.digest()),
                },
                provenance: Provenance {
                    source: source.into(),
                    created_ms: now_ms(),
                },
                fork_of: None,
                hints,
                sealed: None,
            })
            .map_err(|error| error.to_string())?;
        let mut editions = (self.chain.as_ref())
            .map(|chain| chain.operations().to_vec())
            .unwrap_or_default();
        editions.push(edition);
        let chain = verify_edition_chain(&log, &editions, EditionLimits::default())
            .map_err(|error| error.to_string())?;
        write(&self.root.join(EDITIONS), &encode_evidence(&editions))?;
        self.chain = Some(chain);
        Ok(())
    }

    pub(crate) fn encoded_editions(&self) -> Option<Vec<u8>> {
        self.chain
            .as_ref()
            .map(|chain| encode_evidence(chain.operations()))
    }

    pub(crate) fn accept_verified(
        &mut self,
        log: [u8; 32],
        editions: &[u8],
        snapshot: &[u8],
    ) -> Result<(), String> {
        if let Some(existing) = self.log
            && existing != log
        {
            return Err("release log key does not match the stored page".into());
        }
        let limits = EditionLimits::default();
        let parsed = decode_evidence(editions, limits).map_err(|error| error.to_string())?;
        let chain =
            verify_edition_chain(&log, &parsed, limits).map_err(|error| error.to_string())?;
        let content = HeldContent::new(snapshot);
        if chain.head().body.content.digest() != content.digest() {
            return Err("snapshot digest does not match the signed edition head".into());
        }
        if let Some(current) = &self.chain
            && chain.head().seq_num < current.head().seq_num
        {
            return Err("refusing an older edition sequence than the stored head".into());
        }
        if self.log.is_none() {
            write(&self.root.join(LOG), crate::settings::hex32(&log).as_bytes())?;
            self.log = Some(log);
        }
        write(&self.root.join(SNAPSHOT), snapshot)?;
        write(&self.root.join(EDITIONS), editions)?;
        self.snapshot = Some(Arc::new(content));
        self.chain = Some(chain);
        Ok(())
    }

    pub(super) fn replication(&self, holders: &[PlannedHolder]) -> Option<Replication> {
        let head = self.chain.as_ref()?.head();
        let ids = holders.iter().map(|h| h.target.holder.to_bytes()).collect();
        Some(Replication::new(self.log?, head.id.0, head.seq_num, ids).with_content())
    }

    pub(super) fn status(&self, holders: &[PlannedHolder]) -> ReleaseStatus {
        let head = self.chain.as_ref().map(EditionChain::head);
        let awaiting = holders.iter().map(|h| h.target.holder.to_bytes()).collect();
        ReleaseStatus {
            log: self.log,
            sequence: head.map(|head| head.seq_num),
            snapshot_digest: head.map(|head| head.body.content.digest()),
            replication: match holders.is_empty() {
                true => ReplicationStatus::Unconfigured,
                false => ReplicationStatus::Pending { awaiting },
            },
            holders: holders.len(),
            problem: None,
        }
    }
}

fn read(path: &Path, limit: u64) -> Result<Option<Vec<u8>>, String> {
    let refused = |error: std::io::Error| format!("could not read {}: {error}", path.display());
    match std::fs::metadata(path) {
        Ok(found) if found.len() > limit => Err(format!("{} is too large", path.display())),
        Ok(_) => std::fs::read(path).map(Some).map_err(refused),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(refused(error)),
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let refused = |error: std::io::Error| format!("could not write {}: {error}", path.display());
    let temporary = path.with_extension("tmp");
    let mut file = std::fs::File::create(&temporary).map_err(refused)?;
    file.write_all(bytes).map_err(refused)?;
    file.sync_all().map_err(refused)?;
    drop(file);
    std::fs::rename(&temporary, path).map_err(refused)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}
