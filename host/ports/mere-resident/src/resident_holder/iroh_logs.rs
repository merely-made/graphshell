use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};
use std::time::Duration;

use muniment::{MemoryBackend, RedbBackend};
use murm_holder::{Agreement, HolderNode, HolderService};
use murm_resolve::{Ask, Carrier, Hint, Local, P2pandaAdapter, Pull, PullError};
use murm_sync::{StreamSession, StreamSyncError, StreamSyncLimits, StreamSyncOutcome};
use personae::Ed25519Keypair;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, ReadBuf};
use tokio::sync::{Notify, watch};

use super::i2p_keys::receiving_key_exists;
use crate::settings::{hex32, parse_hex32};

const RECORD: &str = "iroh-logs.json";
const UNREADABLE: &str = "iroh-logs.json could not be read, so held logs without an iroh hint \
     are not served or announced over iroh; add an iroh hint to those that should be";
const UNWRITTEN: &str = "iroh-logs.json could not be written, so after a restart a log received \
     over iroh may need an iroh hint to be served and announced there";
const VERSION: u8 = 1;
const PUSH_REQUEST: u8 = b'P';

/// What the owner should know about this holder, each said once.
#[derive(Clone)]
pub(super) struct StatusNotes(Rc<watch::Sender<Option<String>>>);

impl StatusNotes {
    pub fn new() -> Self {
        Self(Rc::new(watch::Sender::new(None)))
    }

    pub fn add(&self, note: &str) {
        self.0.send_if_modified(|notes| {
            match notes {
                Some(said) if said.contains(note) => return false,
                Some(said) => {
                    said.push_str("; ");
                    said.push_str(note);
                },
                None => *notes = Some(note.to_owned()),
            }
            tracing::info!("{note}");
            true
        });
    }

    pub fn watch(&self) -> watch::Receiver<Option<String>> {
        self.0.subscribe()
    }
}

/// Which held logs came over iroh. With both carriers on, the others stay off iroh unless
/// the owner gave them an iroh hint.
#[derive(Clone)]
pub(super) struct IrohLogs(Rc<Inner>);

struct Inner {
    path: PathBuf,
    apart: bool,
    known: RefCell<BTreeSet<[u8; 32]>>,
    /// Recorded when a refresh read them over iroh, before they were stored.
    expected: RefCell<BTreeSet<[u8; 32]>>,
    brought_by_i2p: RefCell<BTreeSet<[u8; 32]>>,
    over_i2p: Arriving,
    over_iroh: Arriving,
    settled: Notify,
    nothing: HolderNode<MemoryBackend>,
    notes: StatusNotes,
}

type Arriving = RefCell<BTreeMap<[u8; 32], usize>>;

fn arrives(arriving: &Arriving, log: &[u8; 32]) -> bool {
    arriving.borrow().contains_key(log)
}

struct Arrival<'a> {
    logs: &'a Inner,
    arriving: &'a Arriving,
    log: [u8; 32],
}

impl<'a> Arrival<'a> {
    fn begin(logs: &'a Inner, arriving: &'a Arriving, log: [u8; 32]) -> Self {
        *arriving.borrow_mut().entry(log).or_default() += 1;
        Self {
            logs,
            arriving,
            log,
        }
    }
}

impl Drop for Arrival<'_> {
    fn drop(&mut self) {
        let mut arriving = self.arriving.borrow_mut();
        if let Some(count) = arriving.get_mut(&self.log) {
            *count -= 1;
            if *count == 0 {
                arriving.remove(&self.log);
            }
        }
        self.logs.settled.notify_waiters();
    }
}

fn read_record(path: &Path) -> Result<Option<BTreeSet<[u8; 32]>>, ()> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(()),
    };
    let logs: Vec<String> = serde_json::from_slice(&bytes).map_err(drop)?;
    let logs: Result<_, _> = logs.iter().map(|log| parse_hex32(log)).collect();
    logs.map(Some).map_err(drop)
}

async fn holds(node: &HolderNode<RedbBackend>, log: &[u8; 32]) -> bool {
    !matches!(node.head(log).await, Ok(None))
}

impl IrohLogs {
    /// Opens the record before any I2P key is made: a holder with neither has only ever
    /// received over iroh.
    pub async fn open(
        root: &Path,
        node: &HolderNode<RedbBackend>,
        listed: &[Agreement],
        apart: bool,
        notes: StatusNotes,
    ) -> Self {
        let path = root.join(RECORD);
        let mut held = BTreeSet::new();
        for agreement in listed {
            if holds(node, &agreement.log).await {
                held.insert(agreement.log);
            }
        }
        let recorded = read_record(&path);
        let mut known = match &recorded {
            Ok(Some(recorded)) => recorded.intersection(&held).copied().collect(),
            Ok(None) if !receiving_key_exists(root) => held,
            Ok(None) => BTreeSet::new(),
            Err(()) => {
                notes.add(UNREADABLE);
                BTreeSet::new()
            },
        };
        known.extend(node.brought_logs());
        let write = recorded.is_ok_and(|recorded| recorded.as_ref() != Some(&known));
        let logs = Self(Rc::new(Inner {
            path,
            apart,
            known: RefCell::new(known),
            expected: RefCell::default(),
            brought_by_i2p: RefCell::default(),
            over_i2p: Arriving::default(),
            over_iroh: Arriving::default(),
            settled: Notify::new(),
            nothing: HolderNode::new(MemoryBackend::new(), Ed25519Keypair::from_seed([0; 32]), 0),
            notes,
        }));
        if write {
            logs.write();
        }
        logs
    }

    fn write(&self) {
        let known: Vec<String> = self.0.known.borrow().iter().map(hex32).collect();
        let temporary = self.0.path.with_extension("tmp");
        let written = serde_json::to_vec(&known)
            .map_err(std::io::Error::from)
            .and_then(|bytes| std::fs::write(&temporary, bytes))
            .and_then(|()| std::fs::rename(&temporary, &self.0.path));
        if written.is_err() {
            self.0.notes.add(UNWRITTEN);
        }
    }

    pub fn allows(&self, log: &[u8; 32], hints: &[Hint]) -> bool {
        let hinted = |hint: &Hint| matches!(hint, Hint::Peer(_) | Hint::NoiseTcp { .. });
        !self.0.apart || hints.iter().any(hinted) || self.0.known.borrow().contains(log)
    }

    /// True when that changes which logs are announced.
    pub fn came_over_iroh(&self, log: [u8; 32]) -> bool {
        let expected = self.0.expected.borrow_mut().remove(&log);
        if !expected {
            if !self.0.known.borrow_mut().insert(log) {
                return false;
            }
            self.write();
        }
        self.0.apart
    }

    /// Records a log before it is stored, so that stopping in between cannot lose it.
    fn expect_over_iroh(&self, log: [u8; 32]) {
        if self.0.known.borrow_mut().insert(log) {
            self.0.expected.borrow_mut().insert(log);
            self.write();
        }
    }

    /// Takes back what a refresh expected: nothing was stored, or it came another way.
    pub fn did_not_come_over_iroh(&self, log: &[u8; 32]) {
        if self.0.expected.borrow_mut().remove(log) {
            self.0.known.borrow_mut().remove(log);
            self.write();
        }
    }

    #[cfg(feature = "i2p")]
    pub fn came_over_i2p(&self, log: [u8; 32]) {
        self.0.brought_by_i2p.borrow_mut().insert(log);
    }

    /// A push is stored a moment before it is recorded, and its sender may already ask on.
    async fn arrivals_settle(&self, log: &[u8; 32], patience: Duration) {
        let settled = async {
            loop {
                let changed = self.0.settled.notified();
                tokio::pin!(changed);
                changed.as_mut().enable();
                if !arrives(&self.0.over_iroh, log) {
                    return;
                }
                changed.await;
            }
        };
        let _ = tokio::time::timeout(patience, settled).await;
    }
}

pub(super) struct Shared {
    pub overlay: Rc<P2pandaAdapter>,
    pub logs: IrohLogs,
}

impl Carrier for Shared {
    fn name(&self) -> &'static str {
        self.overlay.name()
    }

    fn routes<'a>(&'a self, ask: &'a Ask<'a>) -> Local<'a, Vec<murm_resolve::Route>> {
        if !self.logs.allows(&ask.key, ask.hints) {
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

/// Records the logs that an iroh or direct carrier reads for the first time.
pub(super) struct Recorded<C> {
    pub carrier: C,
    pub node: Rc<HolderNode<RedbBackend>>,
    pub logs: IrohLogs,
}

impl<C: Carrier> Carrier for Recorded<C> {
    fn name(&self) -> &'static str {
        self.carrier.name()
    }

    fn routes<'a>(&'a self, ask: &'a Ask<'a>) -> Local<'a, Vec<murm_resolve::Route>> {
        self.carrier.routes(ask)
    }

    fn pull<'a>(
        &'a self,
        route: &'a murm_resolve::Route,
        ask: &'a Ask<'a>,
        session: Pull,
    ) -> Local<'a, Result<StreamSyncOutcome, PullError>> {
        Box::pin(async move {
            let is_log = matches!(session, Pull::Log(_));
            let outcome = self.carrier.pull(route, ask, session).await;
            if is_log && outcome.is_ok() && !holds(&self.node, &ask.key).await {
                self.logs.expect_over_iroh(ask.key);
            }
            outcome
        })
    }
}

async fn within<T>(
    deadline: Duration,
    read: impl Future<Output = std::io::Result<T>>,
) -> Result<T, StreamSyncError> {
    match tokio::time::timeout(deadline, read).await {
        Ok(done) => done.map_err(|error| StreamSyncError::Protocol(error.to_string())),
        Err(_) => Err(StreamSyncError::Deadline),
    }
}

/// A request's kind and log, read ahead and then given back to the service.
struct Request<St> {
    head: [u8; 34],
    given: usize,
    stream: St,
}

impl<St: AsyncRead + Unpin> Request<St> {
    async fn read(mut stream: St, deadline: Duration) -> Result<Self, StreamSyncError> {
        let mut head = [0u8; 34];
        within(deadline, stream.read_exact(&mut head[..2])).await?;
        if head[1] != VERSION {
            let refused = "unsupported holder request version";
            return Err(StreamSyncError::Protocol(refused.into()));
        }
        within(deadline, stream.read_exact(&mut head[2..])).await?;
        Ok(Self {
            head,
            given: 0,
            stream,
        })
    }

    fn log(&self) -> [u8; 32] {
        let mut log = [0u8; 32];
        log.copy_from_slice(&self.head[2..]);
        log
    }

    fn is_push(&self) -> bool {
        self.head[0] == PUSH_REQUEST
    }
}

impl<St: AsyncRead + Unpin> AsyncRead for Request<St> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let given = self.given;
        if given < self.head.len() {
            let take = (self.head.len() - given).min(buf.remaining());
            buf.put_slice(&self.head[given..given + take]);
            self.given += take;
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl<St: AsyncWrite + Unpin> AsyncWrite for Request<St> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(cx, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

/// Serves one iroh session and records a log that its push brought. A stranger is told
/// "not held" of a log that is held over I2P alone.
pub(super) struct IrohService {
    pub logs: IrohLogs,
    pub node: Rc<HolderNode<RedbBackend>>,
    pub listed: Rc<Vec<Agreement>>,
    pub inner: HolderService<RedbBackend>,
    pub stranger: bool,
    pub announce: Rc<Cell<bool>>,
}

impl IrohService {
    fn allows(&self, log: &[u8; 32]) -> bool {
        let listed = self.listed.iter().find(|held| held.log == *log);
        self.logs
            .allows(log, listed.map_or(&[], |held| &held.hints))
    }
}

impl StreamSession for IrohService {
    async fn run<St>(
        self,
        stream: St,
        limits: StreamSyncLimits,
    ) -> Result<StreamSyncOutcome, StreamSyncError>
    where
        St: AsyncRead + AsyncWrite + Unpin,
    {
        let request = Request::read(stream, limits.deadline()).await?;
        let log = request.log();
        if !self.node.is_agreed(&log) {
            return self.inner.run(request, limits).await;
        }
        let held = holds(&self.node, &log).await;
        if self.stranger && held && !self.allows(&log) {
            self.logs.arrivals_settle(&log, limits.deadline()).await;
            if !self.allows(&log) {
                return self.logs.0.nothing.service().run(request, limits).await;
            }
        }
        if !request.is_push() || held {
            return self.inner.run(request, limits).await;
        }
        let logs = self.logs.0.clone();
        let _arrival = Arrival::begin(&logs, &logs.over_iroh, log);
        let outcome = self.inner.run(request, limits).await;
        let only_iroh =
            !arrives(&logs.over_i2p, &log) && !logs.brought_by_i2p.borrow().contains(&log);
        let gave = outcome.as_ref().is_ok_and(|outcome| outcome.accepted > 0);
        if (only_iroh || gave)
            && matches!(self.node.head(&log).await, Ok(Some(_)))
            && self.logs.came_over_iroh(log)
        {
            self.announce.set(true);
        }
        outcome
    }
}

/// Serves one I2P session and remembers a log that its push brought.
#[cfg(feature = "i2p")]
pub(super) struct I2pService {
    pub logs: IrohLogs,
    pub node: Rc<HolderNode<RedbBackend>>,
    pub inner: HolderService<RedbBackend>,
}

#[cfg(feature = "i2p")]
impl StreamSession for I2pService {
    async fn run<St>(
        self,
        stream: St,
        limits: StreamSyncLimits,
    ) -> Result<StreamSyncOutcome, StreamSyncError>
    where
        St: AsyncRead + AsyncWrite + Unpin,
    {
        let request = Request::read(stream, limits.deadline()).await?;
        let log = request.log();
        if !request.is_push() || !self.node.is_agreed(&log) || holds(&self.node, &log).await {
            return self.inner.run(request, limits).await;
        }
        let logs = self.logs.0.clone();
        let _arrival = Arrival::begin(&logs, &logs.over_i2p, log);
        let outcome = self.inner.run(request, limits).await;
        let gave = outcome.as_ref().is_ok_and(|outcome| outcome.accepted > 0);
        let iroh = arrives(&logs.over_iroh, &log) || logs.known.borrow().contains(&log);
        if (gave || !iroh) && holds(&self.node, &log).await {
            self.logs.came_over_i2p(log);
        }
        outcome
    }
}
