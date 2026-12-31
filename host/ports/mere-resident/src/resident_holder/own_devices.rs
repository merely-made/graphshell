use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use muniment::RedbBackend;
use murm_holder::{Agreement, Allowance, HolderNode};
use murm_resolve::{Ask, Carrier, Hint, Local, P2pandaAdapter, Pull, PullError, release_alpn};
use murm_sync::{StreamSession, StreamSyncError, StreamSyncLimits, StreamSyncOutcome};
use murm_sync::sync_lane::SyncLane;
use serde::{Deserialize, Serialize};
use stickleback::edition::{EditionChain, EditionId, edition_topic};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::{mpsc, oneshot};
use transport::security::SetupLimits;
use transport::{AcceptedSession, IrohStream, Transport};

mod paired;
pub use paired::{PairedShelf, leave_with};

use super::{Retention, default_max_content_bytes, default_max_editions};
use crate::settings::{hex32, parse_hex32};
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

pub(super) struct IrohKnownLogs {
    path: PathBuf,
    logs: BTreeSet<[u8; 32]>,
}

impl IrohKnownLogs {
    pub fn open(root: &Path, listed: &[Agreement]) -> Self {
        let path = root.join("iroh-logs.json");
        let logs = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Vec<String>>(&bytes).ok())
            .into_iter()
            .flatten()
            .filter_map(|hex| parse_hex32(&hex).ok())
            .filter(|log| listed.iter().any(|held| held.log == *log))
            .collect();
        Self { path, logs }
    }

    fn record(&mut self, log: [u8; 32]) -> bool {
        if !self.logs.insert(log) {
            return false;
        }
        let encoded: Vec<String> = self.logs.iter().map(hex32).collect();
        if let Ok(bytes) = serde_json::to_vec(&encoded) {
            let _ = std::fs::write(&self.path, bytes);
        }
        true
    }
}

#[derive(Clone)]
pub(super) enum IrohTopicsPolicy {
    AllListed,
    Isolated(Rc<RefCell<IrohKnownLogs>>),
}

fn has_iroh_hint(hints: &[Hint]) -> bool {
    hints
        .iter()
        .any(|hint| matches!(hint, Hint::Peer(_) | Hint::NoiseTcp { .. }))
}

impl IrohTopicsPolicy {
    pub fn allows_on_iroh(&self, log: &[u8; 32], hints: &[Hint]) -> bool {
        match self {
            Self::AllListed => true,
            Self::Isolated(known) => has_iroh_hint(hints) || known.borrow().logs.contains(log),
        }
    }

    pub fn note_iroh_received(&self, log: [u8; 32]) -> bool {
        match self {
            Self::AllListed => false,
            Self::Isolated(known) => known.borrow_mut().record(log),
        }
    }
}

pub(super) struct Shared {
    pub(super) overlay: Rc<P2pandaAdapter>,
    pub(super) policy: IrohTopicsPolicy,
}

impl Carrier for Shared {
    fn name(&self) -> &'static str {
        self.overlay.name()
    }

    fn routes<'a>(&'a self, ask: &'a Ask<'a>) -> Local<'a, Vec<murm_resolve::Route>> {
        if !self.policy.allows_on_iroh(&ask.key, ask.hints) {
            return Box::pin(async { Vec::new() });
        }
        self.overlay.routes(ask)
    }

    fn pull<'a>(
        &'a self,
        route: &'a murm_resolve::Route,
        ask: &'a Ask<'a>,
        session: Pull,
    ) -> Local<'a, Result<StreamSyncOutcome, PullError>> {
        self.overlay.pull(route, ask, session)
    }
}

pub(super) struct ObservedIrohService<S> {
    pub(super) inner: S,
    pub(super) pushed_log: Rc<RefCell<Option<[u8; 32]>>>,
}

struct ObservePrefix<'a, St> {
    inner: &'a mut St,
    buf: [u8; 34],
    filled: usize,
}

impl<St: AsyncRead + Unpin> AsyncRead for ObservePrefix<'_, St> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        read_buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let before = read_buf.filled().len();
        let poll = Pin::new(&mut *self.inner).poll_read(cx, read_buf);
        if matches!(poll, Poll::Ready(Ok(()))) && self.filled < self.buf.len() {
            let filled = self.filled;
            let added = &read_buf.filled()[before..];
            let take = (self.buf.len() - filled).min(added.len());
            self.buf[filled..filled + take].copy_from_slice(&added[..take]);
            self.filled = filled + take;
        }
        poll
    }
}

impl<St: AsyncWrite + Unpin> AsyncWrite for ObservePrefix<'_, St> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut *self.inner).poll_write(cx, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut *self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut *self.inner).poll_shutdown(cx)
    }
}

impl<S: StreamSession> StreamSession for ObservedIrohService<S> {
    async fn run<St>(
        self,
        mut stream: St,
        limits: StreamSyncLimits,
    ) -> Result<StreamSyncOutcome, StreamSyncError>
    where
        St: AsyncRead + AsyncWrite + Unpin,
    {
        let mut observed = ObservePrefix {
            inner: &mut stream,
            buf: [0u8; 34],
            filled: 0,
        };
        let outcome = self.inner.run(&mut observed, limits).await?;
        if observed.filled == 34 && observed.buf[1] == 1 && matches!(observed.buf[0], b'P' | b'A')
        {
            let mut log = [0u8; 32];
            log.copy_from_slice(&observed.buf[2..34]);
            *self.pushed_log.borrow_mut() = Some(log);
        }
        Ok(outcome)
    }
}

/// Tells other devices which logs can be read here.
pub(super) async fn announce(
    overlay: &P2pandaAdapter,
    listed: &[Agreement],
    node: &HolderNode<RedbBackend>,
    policy: &IrohTopicsPolicy,
) -> Result<(), String> {
    let logs = listed
        .iter()
        .filter(|held| policy.allows_on_iroh(&held.log, &held.hints))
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
    listed: Vec<Agreement>,
    policy: IrohTopicsPolicy,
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
                match arrived {
                    Arrival::Session(arrived) => {
                        let (lane, service) = (lane.clone(), node.service().for_own_device());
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
                let holds = node.brought_logs().len();
                if holds != known {
                    known = holds;
                    tracing::info!(logs = holds, "holding logs left by paired devices");
                    if let Some(overlay) = &overlay
                        && let Err(error) = announce(overlay, &listed, &node, &policy).await
                    {
                        tracing::warn!(%error, "logs left here are not announced");
                    }
                }
            },
        }
    }
}

#[cfg(test)]
mod tests;
