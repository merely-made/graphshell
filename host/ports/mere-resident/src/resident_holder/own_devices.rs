use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use muniment::RedbBackend;
use murm_holder::{Agreement, Allowance, HolderNode};
use murm_resolve::{P2pandaAdapter, release_alpn};
use murm_sync::sync_lane::SyncLane;
use serde::{Deserialize, Serialize};
use stickleback::edition::{EditionChain, EditionId, edition_topic};
use tokio::sync::{mpsc, oneshot};
use transport::security::SetupLimits;
use transport::{AcceptedSession, IrohStream, Transport};

mod paired;
pub use paired::{PairedShelf, leave_with};

use super::iroh_logs::{IrohLogs, IrohService};
use super::{Retention, default_max_content_bytes, default_max_editions};
use crate::sync::personal_sync_host::PersonalSyncHost;

pub(super) const AT_ONCE: usize = 4;
const FIRST_STREAM: Duration = Duration::from_secs(10);

/// What the owner's paired devices may leave here without each log being listed.
/// `max_logs = 0` turns it off and lets go of what they left.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct OwnDeviceSettings {
    pub max_logs: usize,
    pub max_total_bytes: u64,
    pub max_log_bytes: u64,
}

impl Default for OwnDeviceSettings {
    fn default() -> Self {
        Self {
            max_logs: 1024,
            max_total_bytes: 1024 * 1024 * 1024,
            max_log_bytes: default_max_content_bytes(),
        }
    }
}

impl OwnDeviceSettings {
    pub(super) fn allowance(&self) -> Option<Allowance> {
        (self.max_logs > 0).then(|| Allowance {
            max_logs: self.max_logs,
            max_total_bytes: self.max_total_bytes,
            each: Retention {
                max_editions: default_max_editions(),
                max_content_bytes: self.max_log_bytes,
                hold_until_ms: u64::MAX,
            },
        })
    }
}

/// What reaches the holder from outside its own thread.
pub(super) enum Arrival {
    Session(AcceptedSession<IrohStream>),
    Wanted {
        log: [u8; 32],
        edition: Option<EditionId>,
        reply: oneshot::Sender<Option<Release>>,
    },
}

pub(super) type Release = (EditionChain, Vec<u8>);

/// Reads what this computer's own holder keeps.
#[derive(Clone)]
pub struct HeldHere(pub(super) mpsc::Sender<Arrival>);

impl HeldHere {
    async fn read(&self, log: [u8; 32], edition: Option<EditionId>) -> Option<Release> {
        let (reply, read) = oneshot::channel();
        let wanted = Arrival::Wanted {
            log,
            edition,
            reply,
        };
        self.0.send(wanted).await.ok()?;
        read.await.ok()?
    }
}

async fn held(
    node: &HolderNode<RedbBackend>,
    log: [u8; 32],
    edition: Option<EditionId>,
) -> Option<Release> {
    if !node.is_agreed(&log) {
        return None;
    }
    let chain = node.chain(&log).await.ok()??;
    let chosen = match edition {
        Some(id) => chain.get(&id)?,
        None => chain.head(),
    };
    let digest = chosen.body.content.digest();
    let content = node.content(&log, &digest).await.ok()??;
    Some((chain, content))
}

/// Passes on holder sessions that paired devices open on the personal graph's carrier.
pub(super) async fn receive(host: Arc<PersonalSyncHost>, sessions: mpsc::Sender<Arrival>) {
    let carrier = host.stage_transport();
    let alpn = release_alpn();
    if let Err(error) = carrier.register_bounded_alpn(alpn.clone(), AT_ONCE, FIRST_STREAM) {
        tracing::warn!(%error, "the holder cannot listen to paired devices");
        return;
    }
    loop {
        let arrived = tokio::select! {
            arrived = carrier.accept_observed(alpn.clone()) => arrived,
            () = sessions.closed() => break,
        };
        let Ok((session, _)) = arrived else { break };
        let own = session.is_transport_authenticated()
            && session
                .peer
                .is_some_and(|peer| host.is_own_device(&peer.to_bytes()));
        if !own {
            tracing::warn!("the holder refused a device that is not paired");
            continue;
        }
        if sessions.send(Arrival::Session(session)).await.is_err() {
            break;
        }
    }
    carrier.stop_accepting(&alpn);
}

/// Tells other devices which logs can be read here.
pub(super) async fn announce(
    overlay: &P2pandaAdapter,
    listed: &[Agreement],
    node: &HolderNode<RedbBackend>,
    iroh_logs: &IrohLogs,
) -> Result<(), String> {
    let logs = listed
        .iter()
        .filter(|held| iroh_logs.allows(&held.log, &held.hints))
        .map(|held| held.log)
        .chain(node.brought_logs());
    let topics: Vec<_> = logs.map(|log| *edition_topic(&log).as_bytes()).collect();
    let overlay = overlay.transport();
    let done = overlay.set_topics(overlay.local_peer_id(), &topics).await;
    done.map_err(|error| error.to_string())
}

pub(super) async fn take_in(
    node: Rc<HolderNode<RedbBackend>>,
    overlay: Option<Rc<P2pandaAdapter>>,
    listed: Rc<Vec<Agreement>>,
    iroh_logs: IrohLogs,
    mut arrivals: mpsc::Receiver<Arrival>,
) {
    let slots = AT_ONCE;
    let lane = Rc::new(SyncLane::new(release_alpn(), slots, SetupLimits::default()));
    let mut known = node.brought_logs().len();
    let changed = Rc::new(Cell::new(false));
    let mut sessions = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            arrived = arrivals.recv(), if sessions.len() < slots => {
                let Some(arrived) = arrived else { break };
                match arrived {
                    Arrival::Session(arrived) => {
                        let lane = lane.clone();
                        let service = IrohService {
                            logs: iroh_logs.clone(),
                            node: node.clone(),
                            listed: listed.clone(),
                            inner: node.service().for_own_device(),
                            stranger: false,
                            announce: changed.clone(),
                        };
                        sessions.spawn_local(async move {
                            if let Err(error) = lane.serve_native(arrived, |_| true, service).await {
                                tracing::debug!(%error, "a paired device's holder session ended early");
                            }
                        });
                    },
                    Arrival::Wanted { log, edition, reply } => {
                        let node = node.clone();
                        sessions.spawn_local(async move {
                            let _ = reply.send(held(&node, log, edition).await);
                        });
                    },
                }
            },
            Some(_) = sessions.join_next() => {
                let brought = node.brought_logs();
                for log in &brought {
                    iroh_logs.came_over_iroh(*log);
                }
                if brought.len() != known {
                    known = brought.len();
                    changed.set(true);
                    tracing::info!(logs = known, "holding logs left by paired devices");
                }
                if changed.take()
                    && let Some(overlay) = &overlay
                    && let Err(error) = announce(overlay, &listed, &node, &iroh_logs).await
                {
                    tracing::warn!(%error, "logs left here are not announced");
                }
            },
        }
    }
}

#[cfg(test)]
mod tests;
