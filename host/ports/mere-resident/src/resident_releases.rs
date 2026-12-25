use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chirograph::CardValueV1;
use dramatis_resident::custody_host::ResidentCustody;
use murm_holder::{
    HolderTarget, IrohDialer, Reach, Replication, ReplicationStatus, Round, push, push_content,
    request_acks,
};
use murm_sync::overlay::HostPolicy;
use personae::UnassociatedKeypair;
use serde::{Deserialize, Serialize};
use site_model::{MAX_ENCODED_SNAPSHOT_BYTES, PublishedSnapshotV1};
use stickleback::edition::{
    ContentRef, EditionBody, EditionChain, EditionId, EditionKind, EditionLimits, EditionWriter,
    Provenance, decode_evidence, encode_evidence, verify_edition_chain,
};
use stickleback::{SigningRefusal, WriterKey};
use tokio::sync::{oneshot, watch};
use transport::content::HeldContent;
use transport::{IrohTransport, PeerAddr, PeerID, decode_peer_ticket};

const KEY_OWNER: &str = "mere-resident/published-site-log";
const LOG: &str = "log.key";
const EDITIONS: &str = "editions.bin";
const SNAPSHOT: &str = "snapshot.json";
const FIRST_RETRY: Duration = Duration::from_secs(15);
const LAST_RETRY: Duration = Duration::from_secs(60 * 60);
const MAX_HOLDERS: usize = 64;
const MAX_HINTS: usize = 16;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ReleaseLaneSettings {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub holders: Vec<String>,
    pub relay_only: bool,
}

impl Default for ReleaseLaneSettings {
    fn default() -> Self {
        Self {
            holders: Vec::new(),
            relay_only: true,
        }
    }
}

impl ReleaseLaneSettings {
    fn targets(&self) -> Result<Vec<HolderTarget>, String> {
        if self.holders.len() > MAX_HOLDERS {
            return Err(format!("a release goes to at most {MAX_HOLDERS} holders"));
        }
        let mut targets: Vec<HolderTarget> = Vec::new();
        for ticket in &self.holders {
            let (holder, addrs) = decode_peer_ticket(ticket).map_err(|e| e.to_string())?;
            if self.relay_only && !addrs.iter().any(|a| matches!(a, PeerAddr::Relay(_))) {
                return Err("a holder ticket names no relay, and this lane is relay-only".into());
            }
            if targets.iter().all(|known| known.holder != holder) {
                targets.push(HolderTarget {
                    holder,
                    reach: Reach::Peer(holder),
                });
            }
        }
        Ok(targets)
    }
}

pub trait ReleaseKeys: Send + Sync {
    fn create(&self) -> Result<[u8; 32], String>;

    fn sign(&self, log: [u8; 32], message: &[u8]) -> Result<[u8; 64], String>;
}

impl ReleaseKeys for Arc<dyn ResidentCustody> {
    fn create(&self) -> Result<[u8; 32], String> {
        self.unassociated_key(KEY_OWNER)
            .map_err(|refusal| format!("{refusal:?}"))
    }

    fn sign(&self, log: [u8; 32], message: &[u8]) -> Result<[u8; 64], String> {
        self.unassociated_sign(KEY_OWNER, log, message)
            .map_err(|refusal| format!("{refusal:?}"))
    }
}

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseStatus {
    pub log: Option<[u8; 32]>,
    pub sequence: Option<u32>,
    pub snapshot_digest: Option<[u8; 32]>,
    pub replication: ReplicationStatus,
    pub holders: usize,
    pub problem: Option<String>,
}

impl ReleaseStatus {
    pub(crate) fn card_values(&self) -> Vec<CardValueV1> {
        let mut values = vec![("Holders", self.summary())];
        if let (Some(log), Some(sequence)) = (&self.log, self.sequence) {
            values.push(("Release log", crate::settings::hex32(log)));
            values.push(("Release", sequence.to_string()));
        }
        if let Some(problem) = &self.problem {
            values.push(("Release problem", problem.clone()));
        }
        values
            .into_iter()
            .map(|(label, value)| CardValueV1 {
                label: label.into(),
                value,
            })
            .collect()
    }

    #[must_use]
    pub fn summary(&self) -> String {
        match &self.replication {
            ReplicationStatus::Unconfigured => "no holders configured".into(),
            ReplicationStatus::Replicated => format!("replicated to {} holders", self.holders),
            ReplicationStatus::Pending { awaiting } => format!(
                "replication pending: {} of {} holders confirmed",
                self.holders - awaiting.len(),
                self.holders,
            ),
        }
    }
}

pub enum ReleaseLane {
    Off,
    Unavailable(String),
    Open(ReleasePublisher),
}

impl ReleaseLane {
    pub async fn close(self) -> Result<(), String> {
        match self {
            Self::Open(publisher) => publisher.close().await,
            Self::Off | Self::Unavailable(_) => Ok(()),
        }
    }
}

pub struct ReleasePublisher {
    handle: ReleaseHandle,
    stop: watch::Sender<bool>,
    worker: thread::JoinHandle<()>,
}

#[derive(Clone)]
pub struct ReleaseHandle {
    wanted: Arc<watch::Sender<Option<Arc<Vec<u8>>>>>,
    status: watch::Receiver<ReleaseStatus>,
}

impl ReleaseHandle {
    pub fn publish(&self, snapshot: Vec<u8>) {
        self.wanted.send_replace(Some(Arc::new(snapshot)));
    }

    #[must_use]
    pub fn status(&self) -> ReleaseStatus {
        self.status.borrow().clone()
    }

    #[must_use]
    pub fn watch(&self) -> watch::Receiver<ReleaseStatus> {
        self.status.clone()
    }
}

impl ReleasePublisher {
    pub async fn open(
        root: PathBuf,
        settings: &ReleaseLaneSettings,
        policy: HostPolicy,
        keys: Arc<dyn ReleaseKeys>,
    ) -> Result<Self, String> {
        let targets = settings.targets()?;
        let journal = Journal::open(root)?;
        let (stop, stopped) = watch::channel(false);
        let (wanted, wants) = watch::channel(None);
        let (told, status) = watch::channel(journal.status(&targets));
        let (ready, opened) = oneshot::channel();
        let settings = settings.clone();
        let worker = thread::Builder::new()
            .name("release-publisher".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = ready.send(Err(error.to_string()));
                        return;
                    },
                };
                tokio::task::LocalSet::new().block_on(&runtime, async move {
                    let carrier = match bind(&settings, policy).await {
                        Ok(carrier) => carrier,
                        Err(error) => {
                            let _ = ready.send(Err(error));
                            return;
                        },
                    };
                    let _ = ready.send(Ok(()));
                    let lane = Lane {
                        replication: journal.replication(&targets),
                        journal,
                        keys,
                        targets,
                        carrier,
                        told,
                    };
                    lane.run(wants, stopped).await;
                });
            })
            .map_err(|error| error.to_string())?;
        opened
            .await
            .map_err(|_| "the release publisher stopped while opening".to_string())??;
        Ok(Self {
            handle: ReleaseHandle {
                wanted: Arc::new(wanted),
                status,
            },
            stop,
            worker,
        })
    }

    #[must_use]
    pub fn handle(&self) -> ReleaseHandle {
        self.handle.clone()
    }

    pub async fn close(self) -> Result<(), String> {
        let _ = self.stop.send(true);
        tokio::task::spawn_blocking(move || self.worker.join())
            .await
            .map_err(|error| error.to_string())?
            .map_err(|_| "the release publisher panicked".to_string())
    }
}

async fn bind(
    settings: &ReleaseLaneSettings,
    mut policy: HostPolicy,
) -> Result<Arc<IrohTransport>, String> {
    let mut builder = IrohTransport::builder_for(&UnassociatedKeypair::generate());
    policy.mdns = None;
    if settings.relay_only {
        builder = builder.relay_only();
    }
    let carrier = policy.configure_carrier(builder).bind().await;
    let carrier = carrier.map_err(|error| error.to_string())?;
    for ticket in &settings.holders {
        carrier
            .add_peer_ticket(ticket)
            .await
            .map_err(|error| error.to_string())?;
    }
    Ok(Arc::new(carrier))
}

struct Journal {
    root: PathBuf,
    log: Option<[u8; 32]>,
    chain: Option<EditionChain>,
    snapshot: Option<Arc<HeldContent>>,
}

impl Journal {
    fn open(root: PathBuf) -> Result<Self, String> {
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

    fn keep(&mut self, snapshot: &[u8]) -> Result<(), String> {
        let content = HeldContent::new(snapshot);
        if (self.snapshot.as_ref()).is_some_and(|held| held.digest() == content.digest()) {
            return Ok(());
        }
        write(&self.root.join(SNAPSHOT), snapshot)?;
        self.snapshot = Some(Arc::new(content));
        Ok(())
    }

    fn signed(&self) -> bool {
        let Some(snapshot) = &self.snapshot else {
            return true;
        };
        (self.chain.as_ref())
            .is_some_and(|chain| chain.head().body.content.digest() == snapshot.digest())
    }

    fn sign(
        &mut self,
        keys: &Arc<dyn ReleaseKeys>,
        targets: &[HolderTarget],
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
                    source: "djinn/published-site".into(),
                    created_ms: now_ms(),
                },
                fork_of: None,
                hints: (targets.iter().take(MAX_HINTS))
                    .map(|target| hint(&target.holder))
                    .collect(),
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

    fn replication(&self, targets: &[HolderTarget]) -> Option<Replication> {
        let head = self.chain.as_ref()?.head();
        let holders = targets.iter().map(|t| t.holder.to_bytes()).collect();
        Some(Replication::new(self.log?, head.id.0, head.seq_num, holders).with_content())
    }

    fn status(&self, targets: &[HolderTarget]) -> ReleaseStatus {
        let head = self.chain.as_ref().map(EditionChain::head);
        let awaiting = targets.iter().map(|t| t.holder.to_bytes()).collect();
        ReleaseStatus {
            log: self.log,
            sequence: head.map(|head| head.seq_num),
            snapshot_digest: head.map(|head| head.body.content.digest()),
            replication: match targets.is_empty() {
                true => ReplicationStatus::Unconfigured,
                false => ReplicationStatus::Pending { awaiting },
            },
            holders: targets.len(),
            problem: None,
        }
    }
}

struct Lane {
    journal: Journal,
    keys: Arc<dyn ReleaseKeys>,
    targets: Vec<HolderTarget>,
    carrier: Arc<IrohTransport>,
    replication: Option<Replication>,
    told: watch::Sender<ReleaseStatus>,
}

impl Lane {
    async fn run(
        mut self,
        mut wants: watch::Receiver<Option<Arc<Vec<u8>>>>,
        mut stopped: watch::Receiver<bool>,
    ) {
        let mut retry = FIRST_RETRY;
        loop {
            let wanted = wants.borrow_and_update().clone();
            let settled = tokio::select! {
                _ = stopped.wait_for(|stop| *stop) => return,
                settled = self.attempt(wanted) => settled,
            };
            let wait = async {
                match settled {
                    true => std::future::pending().await,
                    false => tokio::time::sleep(retry).await,
                }
            };
            tokio::select! {
                _ = stopped.wait_for(|stop| *stop) => return,
                changed = wants.changed() => match changed {
                    Ok(()) => retry = FIRST_RETRY,
                    Err(_) => return,
                },
                () = wait => retry = (retry * 2).min(LAST_RETRY),
            }
        }
    }

    async fn attempt(&mut self, wanted: Option<Arc<Vec<u8>>>) -> bool {
        let prepared = self.prepare(wanted.as_deref().map(Vec::as_slice));
        if let Err(problem) = prepared {
            tracing::warn!(%problem, "published site has no signed release yet");
            self.tell(Some(problem));
            return false;
        }
        self.tell(None);
        let problem = self.send().await;
        let settled = !matches!(
            self.told.borrow().replication,
            ReplicationStatus::Pending { .. }
        );
        if !settled {
            self.tell(problem);
        }
        settled
    }

    fn prepare(&mut self, wanted: Option<&[u8]>) -> Result<(), String> {
        if let Some(snapshot) = wanted {
            PublishedSnapshotV1::decode(snapshot)?;
            self.journal.keep(snapshot)?;
        }
        if !self.journal.signed() {
            self.journal.sign(&self.keys, &self.targets)?;
            self.replication = self.journal.replication(&self.targets);
        }
        Ok(())
    }

    async fn send(&mut self) -> Option<String> {
        let (Some(log), Some(chain), Some(snapshot), Some(replication)) = (
            self.journal.log,
            &self.journal.chain,
            &self.journal.snapshot,
            &mut self.replication,
        ) else {
            return None;
        };
        let mut problem = None;
        let dialer = IrohDialer::new(self.carrier.clone());
        for target in &self.targets {
            let holder = target.holder.to_bytes();
            let awaited = matches!(
                replication.status(),
                ReplicationStatus::Pending { awaiting } if awaiting.contains(&holder)
            );
            if !awaited {
                continue;
            }
            let one = std::slice::from_ref(target);
            let mut rounds = push(chain, log, one, &[&dialer]).await;
            if rounds.iter().all(|round| round.result.is_ok()) {
                rounds = push_content(snapshot, log, one, &[&dialer]).await;
            }
            if rounds.iter().all(|round| round.result.is_ok()) {
                rounds = request_acks(replication, one, &[&dialer]).await;
            }
            problem = refusal(rounds).or(problem);
            let status = replication.status();
            self.told.send_modify(|told| told.replication = status);
        }
        problem
    }

    fn tell(&self, problem: Option<String>) {
        let mut status = self.journal.status(&self.targets);
        if let Some(replication) = &self.replication {
            status.replication = replication.status();
        }
        status.problem = problem;
        self.told.send_replace(status);
    }
}

fn refusal(rounds: Vec<Round>) -> Option<String> {
    let failed = rounds.into_iter().find_map(|round| {
        let error = round.result.err()?;
        Some((crate::settings::hex32(&round.holder), error))
    });
    failed.map(|(holder, error)| {
        tracing::warn!(%holder, %error, "a holder has not taken the release");
        format!("holder {holder}: {error}")
    })
}

fn hint(holder: &PeerID) -> String {
    format!("peer:{}", crate::settings::hex32(&holder.to_bytes()))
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
