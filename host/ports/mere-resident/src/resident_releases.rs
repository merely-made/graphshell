use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use chirograph::CardValueV1;
use dramatis_resident::custody_host::ResidentCustody;
use murm_holder::{DialError, Replication, ReplicationStatus, Round, RoundError};
use murm_sync::overlay::HostPolicy;
use serde::{Deserialize, Serialize};
use site_model::PublishedSnapshotV1;
use tokio::sync::{oneshot, watch};

use crate::resident_holder::{HolderWaits, I2pRouter, Turn, until_a_turn};

mod carriers;
mod journal;

use carriers::{HolderRoute, PlannedHolder, PublisherCarriers, parse_holders};
use journal::Journal;

const KEY_OWNER: &str = "mere-resident/published-site-log";
const FIRST_RETRY: Duration = Duration::from_secs(15);
const LAST_RETRY: Duration = Duration::from_secs(60 * 60);
pub(super) const MAX_HOLDERS: usize = 64;
pub(super) const MAX_HINTS: usize = 16;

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
    #[must_use]
    pub fn uses_i2p(&self) -> bool {
        self.holders
            .iter()
            .any(|ticket| ticket.starts_with(carriers::I2P_TICKET_PREFIX))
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

    pub fn log_unavailable(&self) {
        if let Self::Unavailable(reason) = self {
            let reason = crate::resident_holder::redact_indexed_refusal(reason);
            tracing::warn!(%reason, "release publisher unavailable");
        }
    }
}

pub struct ReleasePublisher {
    handle: ReleaseHandle,
    iroh_binds: usize,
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
        Self::open_with_i2p(root, settings, policy, keys, None).await
    }

    pub async fn open_with_i2p(
        root: PathBuf,
        settings: &ReleaseLaneSettings,
        policy: HostPolicy,
        keys: Arc<dyn ReleaseKeys>,
        i2p: Option<I2pRouter>,
    ) -> Result<Self, String> {
        let holders = parse_holders(settings)?;
        let journal = Journal::open(root.clone())?;
        let (stop, stopped) = watch::channel(false);
        let (wanted, wants) = watch::channel(None);
        let (told, status) = watch::channel(journal.status(&holders));
        let (ready, opened) = oneshot::channel();
        let relay_only = settings.relay_only;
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
                    let carriers = match PublisherCarriers::bind(
                        &root, &holders, relay_only, policy, i2p, &stopped,
                    )
                    .await
                    {
                        Ok(carriers) => carriers,
                        Err(error) => {
                            let _ = ready.send(Err(error));
                            return;
                        },
                    };
                    let _ = ready.send(Ok(carriers.iroh_binds()));
                    let lane = Lane {
                        replication: journal.replication(&holders),
                        journal,
                        keys,
                        holders,
                        waits: carriers.waits(),
                        problems: BTreeMap::new(),
                        carriers,
                        told,
                    };
                    lane.run(wants, stopped).await;
                });
            })
            .map_err(|error| error.to_string())?;
        let iroh_binds = opened
            .await
            .map_err(|_| "the release publisher stopped while opening".to_string())??;
        Ok(Self {
            handle: ReleaseHandle {
                wanted: Arc::new(wanted),
                status,
            },
            iroh_binds,
            stop,
            worker,
        })
    }

    #[must_use]
    pub fn handle(&self) -> ReleaseHandle {
        self.handle.clone()
    }

    #[must_use]
    pub fn iroh_endpoints_opened(&self) -> usize {
        self.iroh_binds
    }

    pub async fn close(self) -> Result<(), String> {
        let _ = self.stop.send(true);
        tokio::task::spawn_blocking(move || self.worker.join())
            .await
            .map_err(|error| error.to_string())?
            .map_err(|_| "the release publisher panicked".to_string())
    }
}

struct Lane {
    journal: Journal,
    keys: Arc<dyn ReleaseKeys>,
    holders: Vec<PlannedHolder>,
    carriers: PublisherCarriers,
    replication: Option<Replication>,
    waits: HolderWaits,
    problems: BTreeMap<[u8; 32], String>,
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
            let signed = self.prepare(wanted.as_deref().map(Vec::as_slice));
            match &signed {
                Err(problem) => {
                    tracing::warn!(%problem, "published site has no signed release yet");
                    self.tell(Some(problem.clone()));
                },
                Ok(()) => self.tell(self.problem()),
            }
            let work = async {
                if signed.is_err() {
                    return tokio::time::sleep(retry).await;
                }
                self.send().await;
                self.tell(self.problem());
                self.next_turn().await;
            };
            tokio::select! {
                _ = stopped.wait_for(|stop| *stop) => break,
                changed = wants.changed() => match changed {
                    Ok(()) => {
                        retry = FIRST_RETRY;
                        self.waits.all_due();
                        self.problems.clear();
                    },
                    Err(_) => break,
                },
                () = work => retry = match signed {
                    Ok(()) => FIRST_RETRY,
                    Err(_) => (retry * 2).min(LAST_RETRY),
                },
            }
        }
        self.carriers.shutdown().await;
    }

    fn prepare(&mut self, wanted: Option<&[u8]>) -> Result<(), String> {
        if let Some(snapshot) = wanted {
            PublishedSnapshotV1::decode(snapshot)?;
            self.journal.keep(snapshot)?;
        }
        if !self.journal.signed() {
            self.journal.sign(&self.keys, &self.holders)?;
            self.replication = self.journal.replication(&self.holders);
        }
        Ok(())
    }

    /// Sends the release to each holder whose turn has come and that has not confirmed it.
    async fn send(&mut self) {
        let (Some(log), Some(chain), Some(snapshot), Some(replication)) = (
            self.journal.log,
            &self.journal.chain,
            &self.journal.snapshot,
            &mut self.replication,
        ) else {
            return;
        };
        for planned in &self.holders {
            let holder = planned.target.holder.to_bytes();
            let hidden = matches!(planned.route, HolderRoute::I2p { .. });
            let name = crate::settings::hex32(&holder);
            if !awaits(replication, &holder) {
                continue;
            }
            match self.carriers.turn(planned, &self.waits) {
                Turn::Now => {},
                Turn::At(_) => continue,
                Turn::Session { .. } => {
                    if !self.carriers.i2p_ready() {
                        let waiting = format!("holder {name}: waiting for I2P");
                        self.problems.insert(holder, waiting);
                    }
                    continue;
                },
            }
            let sent = self
                .carriers
                .send_one(planned, log, chain, snapshot, replication)
                .await;
            let (problem, stale) = match sent {
                Ok((rounds, session)) => {
                    let unreached = |round: &Round| {
                        matches!(round.result, Err(RoundError::Dial(DialError::Lane(_))))
                    };
                    let stale = session.filter(|_| rounds.iter().any(unreached));
                    (refusal(rounds, hidden), stale)
                },
                Err(reason) => {
                    if hidden {
                        tracing::warn!("an I2P holder is not yet reachable");
                    } else {
                        tracing::warn!(%reason, "a holder is not yet reachable");
                    }
                    (Some(format!("holder {name}: {reason}")), None)
                },
            };
            match problem {
                Some(problem) => self.problems.insert(holder, problem),
                None => self.problems.remove(&holder),
            };
            if !awaits(replication, &holder) {
                self.waits.answered(&holder);
            } else if self.carriers.turn(planned, &self.waits) == Turn::Now {
                self.waits.failed(holder, stale);
            }
            let status = replication.status();
            self.told.send_modify(|told| told.replication = status);
        }
    }

    /// Returns once some holder that has not confirmed the release may be tried again.
    async fn next_turn(&self) {
        let awaited = |planned: &&PlannedHolder| {
            let holder = planned.target.holder.to_bytes();
            let ready = self.journal.chain.is_some() && self.journal.snapshot.is_some();
            let replication = self.replication.as_ref().filter(|_| ready);
            replication.is_some_and(|replication| awaits(replication, &holder))
        };
        let turns = || {
            let awaited = self.holders.iter().filter(awaited);
            awaited
                .map(|planned| self.carriers.turn(planned, &self.waits))
                .collect()
        };
        let renew = |stale| self.carriers.renew(stale);
        until_a_turn(turns, self.carriers.sessions(), renew).await;
    }

    fn problem(&self) -> Option<String> {
        let named = |planned: &PlannedHolder| {
            let holder = planned.target.holder.to_bytes();
            self.problems.get(&holder).cloned()
        };
        self.holders.iter().rev().find_map(named)
    }

    fn tell(&self, problem: Option<String>) {
        let mut status = self.journal.status(&self.holders);
        if let Some(replication) = &self.replication {
            status.replication = replication.status();
        }
        status.problem = problem;
        self.told.send_replace(status);
    }
}

fn awaits(replication: &Replication, holder: &[u8; 32]) -> bool {
    matches!(
        replication.status(),
        ReplicationStatus::Pending { awaiting } if awaiting.contains(holder)
    )
}

fn refusal(rounds: Vec<Round>, hidden_peer: bool) -> Option<String> {
    let failed = rounds.into_iter().find_map(|round| {
        let error = round.result.err()?;
        Some((crate::settings::hex32(&round.holder), error))
    });
    failed.map(|(holder, error)| {
        if hidden_peer {
            tracing::warn!("an I2P holder has not taken the release");
        } else {
            tracing::warn!(%holder, %error, "a holder has not taken the release");
        }
        format!("holder {holder}: {error}")
    })
}
