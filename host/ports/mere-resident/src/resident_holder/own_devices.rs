use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use muniment::RedbBackend;
use murm_holder::{
    Agreement, Allowance, Dial, DialError, Errand, HolderNode, HolderTarget, Reach, RoundError,
    push, push_content,
};
use murm_resolve::{Ask, Carrier, Local, P2pandaAdapter, Pull, PullError, release_alpn};
use murm_sync::StreamSyncOutcome;
use murm_sync::sync_lane::SyncLane;
use serde::{Deserialize, Serialize};
use stickleback::edition::{EditionChain, edition_topic};
use tokio::sync::mpsc;
use transport::content::HeldContent;
use transport::security::SetupLimits;
use transport::{AcceptedSession, IrohStream, IrohTransport, PeerID, Transport};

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

pub(super) type Arrival = AcceptedSession<IrohStream>;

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
        if sessions.send(session).await.is_err() {
            break;
        }
    }
    carrier.stop_accepting(&alpn);
}

pub(super) struct Shared(pub(super) Rc<P2pandaAdapter>);

impl Carrier for Shared {
    fn name(&self) -> &'static str {
        self.0.name()
    }

    fn routes<'a>(&'a self, ask: &'a Ask<'a>) -> Local<'a, Vec<murm_resolve::Route>> {
        self.0.routes(ask)
    }

    fn pull<'a>(
        &'a self,
        route: &'a murm_resolve::Route,
        ask: &'a Ask<'a>,
        session: Pull,
    ) -> Local<'a, Result<StreamSyncOutcome, PullError>> {
        self.0.pull(route, ask, session)
    }
}

/// Tells other devices which logs can be read here.
pub(super) async fn announce(
    overlay: &P2pandaAdapter,
    listed: &[Agreement],
    node: &HolderNode<RedbBackend>,
) -> Result<(), String> {
    let logs = listed
        .iter()
        .map(|held| held.log)
        .chain(node.brought_logs());
    let topics: Vec<_> = logs.map(|log| *edition_topic(&log).as_bytes()).collect();
    let overlay = overlay.transport();
    let done = overlay.set_topics(overlay.local_peer_id(), &topics).await;
    done.map_err(|error| error.to_string())
}

pub(super) async fn take_in(
    node: Rc<HolderNode<RedbBackend>>,
    overlay: Rc<P2pandaAdapter>,
    listed: Vec<Agreement>,
    mut arrivals: mpsc::Receiver<Arrival>,
) {
    let slots = AT_ONCE;
    let lane = Rc::new(SyncLane::new(release_alpn(), slots, SetupLimits::default()));
    let mut known = node.brought_logs().len();
    let mut sessions = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            arrived = arrivals.recv(), if sessions.len() < slots => {
                let Some(arrived) = arrived else { break };
                let (lane, service) = (lane.clone(), node.service().for_own_device());
                sessions.spawn_local(async move {
                    lane.serve_native(arrived, |_| true, service).await
                });
            },
            Some(ended) = sessions.join_next() => {
                if let Ok(Err(error)) = ended {
                    tracing::debug!(%error, "a paired device's holder session ended early");
                }
                let holds = node.brought_logs().len();
                if holds != known {
                    known = holds;
                    tracing::info!(logs = holds, "holding logs left by paired devices");
                    if let Err(error) = announce(&overlay, &listed, &node).await {
                        tracing::warn!(%error, "logs left here are not announced");
                    }
                }
            },
        }
    }
}

struct Paired<'c> {
    carrier: &'c IrohTransport,
    unreached: RefCell<Option<String>>,
}

impl Dial for Paired<'_> {
    fn name(&self) -> &'static str {
        "paired device"
    }

    fn handles(&self, reach: &Reach) -> bool {
        matches!(reach, Reach::Peer(_))
    }

    fn run<'a>(
        &'a self,
        target: &'a HolderTarget,
        _key: [u8; 32],
        errand: Errand,
    ) -> Local<'a, Result<(), DialError>> {
        Box::pin(async move {
            let Reach::Peer(peer) = target.reach else {
                return Err(DialError::NoCarrier);
            };
            SyncLane::new(release_alpn(), AT_ONCE, SetupLimits::default())
                .dial_native(self.carrier, peer, errand)
                .await
                .inspect_err(|error| {
                    self.unreached.replace(Some(error.to_string()));
                })?;
            Ok(())
        })
    }
}

/// Leaves one log and its current content with a paired device that holds releases.
pub async fn leave_with(
    host: &PersonalSyncHost,
    device: [u8; 32],
    chain: &EditionChain,
    content: Arc<HeldContent>,
) -> Result<(), String> {
    if !host.is_own_device(&device) {
        return Err("that computer is not paired with this one".into());
    }
    let peer = PeerID::from_bytes(&device).map_err(|error| error.to_string())?;
    let target = [HolderTarget {
        holder: peer,
        reach: Reach::Peer(peer),
    }];
    let dialer = Paired {
        carrier: host.stage_transport(),
        unreached: RefCell::default(),
    };
    let log = *chain.key();
    let done = |rounds: Vec<murm_holder::Round>| {
        rounds
            .into_iter()
            .next()
            .map_or(Err("nothing was sent".to_owned()), |round| {
                round.result.map_err(|error| in_words(&error, &dialer))
            })
    };
    done(push(chain, log, &target, &[&dialer]).await)?;
    done(push_content(&content, log, &target, &[&dialer]).await)
}

fn in_words(error: &RoundError, dialer: &Paired<'_>) -> String {
    match dialer.unreached.take() {
        Some(reason) => {
            tracing::info!(%reason, "a paired device did not take a log");
            "that computer did not answer, or it does not keep clips".into()
        },
        None => {
            tracing::info!(%error, "a paired device refused a log");
            "that computer has no room for this, or it is too large for it".into()
        },
    }
}

#[cfg(test)]
mod tests;
