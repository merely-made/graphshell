use std::collections::BTreeMap;
use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Context, Poll, Waker};
use std::thread::{Builder, JoinHandle};

use guest_sandbox::wasmtime::{self, Result};
use tokio::io::{AsyncWrite, DuplexStream};
use tokio::sync::watch;

use crate::output::{Cursor, Pipes};
use crate::program::Program;
use crate::requests::Serving;
use crate::{Binding, Budget, Command, Exit, Identity, Inputs};

// Process-local live identities. Do not serialize these as launch instructions.
static NEXT: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RunId(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ViewId {
    pub run: RunId,
    view: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClosePolicy {
    Ask,
    Stop,
    KeepLocal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Close {
    /// The view remains attached until the choice is resolved.
    Choose,
    Closed,
    StopRequested,
}

#[derive(Debug, Clone)]
pub struct Snapshot {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit: Option<Exit>,
    /// The display must not imply output beyond either buffer was captured.
    pub at_capacity: bool,
}

pub(crate) struct Run {
    identity: Identity,
    views: BTreeMap<ViewId, Cursor>,
    stop: watch::Sender<bool>,
    stdin: Option<DuplexStream>,
    writer: Option<ViewId>,
    pub pipes: Pipes,
    worker: Option<JoinHandle<Exit>>,
    pub serving: Option<Serving>,
    exit: Option<Exit>,
}

impl Run {
    pub fn new(identity: Identity, pipes: Pipes) -> Self {
        Self {
            identity,
            views: BTreeMap::new(),
            stop: watch::channel(false).0,
            stdin: None,
            writer: None,
            pipes,
            worker: None,
            serving: None,
            exit: None,
        }
    }

    pub fn stopping(&self) -> bool {
        *self.stop.borrow()
    }

    fn halt(&self) -> bool {
        if let Some(serving) = &self.serving {
            serving.halt();
        }
        !self.stop.send_replace(true)
    }

    fn collect(&mut self, block: bool) {
        let stopping = self.stopping();
        if let Some(serving) = &mut self.serving {
            let idle = serving.collect(block && stopping);
            if stopping && idle {
                self.exit.get_or_insert(Exit::Cancelled);
            }
        }
        if (block || self.worker.as_ref().is_some_and(JoinHandle::is_finished))
            && let Some(worker) = self.worker.take()
        {
            self.exit = Some(
                worker
                    .join()
                    .unwrap_or_else(|_| Exit::Failed("command worker failed".into())),
            );
            self.stdin = None;
            self.writer = None;
        }
    }

    fn snapshot(&mut self, block: bool) -> Snapshot {
        self.collect(block);
        self.pipes
            .read(&mut Cursor::default(), usize::MAX, self.exit.as_ref())
    }

    fn input_open(&mut self, view: ViewId) -> bool {
        self.collect(false);
        self.views.contains_key(&view) && self.stdin.is_some() && !self.stopping()
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.halt();
    }
}

/// Owned by one local host authority. Panes carry only their live view IDs.
/// A release of the book cancels its running commands; it never promotes them
/// to resident jobs.
#[derive(Default)]
pub struct RunBook {
    pub(crate) runs: BTreeMap<RunId, Run>,
}

impl RunBook {
    pub(crate) fn admit(
        program: &Program,
        binding: Binding,
        inputs: &Inputs,
        budget: Budget,
        authorize: impl FnOnce(&Identity, &Inputs) -> bool,
    ) -> Result<()> {
        if !program.is_bound_by(binding, inputs) {
            wasmtime::bail!("component, adapter or inputs changed; inspect again");
        }
        if !authorize(program.identity(), inputs) {
            wasmtime::bail!("launch denied by the host");
        }
        if budget.transfer_bytes == 0 || inputs.stdin.len() > budget.transfer_bytes {
            wasmtime::bail!("input exceeds the transfer budget");
        }
        Ok(())
    }

    pub(crate) fn insert(&mut self, run: Run) -> RunId {
        let id = RunId(NEXT.fetch_add(1, Ordering::Relaxed));
        self.runs.insert(id, run);
        id
    }

    /// Dispatch the already checked bytes on their own worker. The authority
    /// callback must check the supplied resources against current host grants
    /// (also for a saved binding). Neither an artifact nor its key grants access.
    ///
    /// # Errors
    /// Refuses changed bindings, denied inputs, or a failed worker start.
    pub fn launch(
        &mut self,
        command: Command,
        binding: Binding,
        inputs: Inputs,
        budget: Budget,
        authorize: impl FnOnce(&Identity, &Inputs) -> bool,
    ) -> Result<RunId> {
        Self::admit(&command.program, binding, &inputs, budget, authorize)?;
        if inputs.live_stdin && !inputs.stdin.is_empty() {
            wasmtime::bail!("choose live or buffered stdin");
        }
        let limit = budget.transfer_bytes;
        let mut run = Run::new(command.identity().clone(), Pipes::new(limit));
        let signal = run.stop.subscribe();
        let io = run.pipes.clone();
        let reader = inputs.live_stdin.then(|| {
            let (write, read) = tokio::io::duplex(limit);
            run.stdin = Some(write);
            read
        });
        run.worker = Some(Builder::new().name("wasi-command".into()).spawn(move || {
            command
                .execute(inputs, budget, &io, reader, signal)
                .unwrap_or_else(|e| Exit::Failed(format!("{e:#}")))
        })?);
        Ok(self.insert(run))
    }

    /// Runs remain discoverable even with zero attached panes.
    pub fn runs(&self) -> impl Iterator<Item = (RunId, &Identity)> {
        self.runs.iter().map(|(id, r)| (*id, &r.identity))
    }

    /// Attach, duplicate or restore a view, never executing the command.
    /// A missing or no-longer-admitted source stays unbound.
    pub fn attach(
        &mut self,
        id: RunId,
        authorize: impl FnOnce(&Identity) -> bool,
    ) -> Option<ViewId> {
        let run = self.runs.get_mut(&id)?;
        if !authorize(&run.identity) {
            return None;
        }
        let view = ViewId {
            run: id,
            view: NEXT.fetch_add(1, Ordering::Relaxed),
        };
        run.views.insert(view, Cursor::default());
        Some(view)
    }

    /// Called on committed removal only, not on reparenting or hiding.
    /// A response to Choose revalidates membership and liveness here.
    pub fn close(&mut self, view: ViewId, policy: ClosePolicy) -> Option<Close> {
        let run = self.runs.get_mut(&view.run)?;
        if !run.views.contains_key(&view) {
            return None;
        }
        run.collect(false);
        let mut result = Close::Closed;
        if run.views.len() == 1 && run.exit.is_none() && !run.stopping() {
            match policy {
                ClosePolicy::Ask => return Some(Close::Choose),
                ClosePolicy::Stop => {
                    run.halt();
                    result = Close::StopRequested;
                },
                ClosePolicy::KeepLocal => {},
            }
        }
        run.views.remove(&view);
        if run.writer == Some(view) {
            run.writer = None;
        }
        Some(result)
    }

    /// An attached view can discover live input without taking it from the writer.
    pub fn input_open(&mut self, view: ViewId) -> bool {
        self.runs
            .get_mut(&view.run)
            .is_some_and(|run| run.input_open(view))
    }

    /// Give this attached view exclusive ownership of the input stream.
    pub fn focus_input(&mut self, view: ViewId) -> bool {
        let Some(run) = self.runs.get_mut(&view.run) else {
            return false;
        };
        if !run.input_open(view) {
            return false;
        }
        run.writer = Some(view);
        true
    }

    /// Try to forward raw bytes. Keep unsent bytes at the caller for a later attempt.
    ///
    /// # Errors
    /// Reports stale writers, closed input and bounded backpressure (WouldBlock).
    pub fn write(&mut self, view: ViewId, bytes: &[u8]) -> io::Result<usize> {
        let run = self
            .runs
            .get_mut(&view.run)
            .filter(|run| run.writer == Some(view) && !run.stopping())
            .ok_or(io::ErrorKind::PermissionDenied)?;
        let pipe = run.stdin.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        match Pin::new(pipe).poll_write(&mut Context::from_waker(Waker::noop()), bytes) {
            Poll::Ready(result) => result,
            Poll::Pending => Err(io::ErrorKind::WouldBlock.into()),
        }
    }

    /// Deliver EOF. Detaching a view only releases its writer; it is not EOF.
    pub fn end_input(&mut self, view: ViewId) -> bool {
        let Some(run) = self.runs.get_mut(&view.run) else {
            return false;
        };
        if run.writer != Some(view) || !run.input_open(view) {
            return false;
        }
        run.writer = None;
        run.stdin.take().is_some()
    }

    /// Read the entire retained output without advancing the view's cursors.
    pub fn read(&mut self, view: ViewId) -> Option<Snapshot> {
        let run = self.runs.get_mut(&view.run)?;
        run.views.contains_key(&view).then(|| run.snapshot(false))
    }

    /// Read at most this many new bytes from each stream for one attached view.
    /// A fresh view starts at byte zero. Report exit only after both streams
    /// have drained for this view, including any bytes in this final read.
    pub fn read_next(&mut self, view: ViewId, max_bytes_per_stream: usize) -> Option<Snapshot> {
        let run = self.runs.get_mut(&view.run)?;
        run.collect(false);
        let cursor = run.views.get_mut(&view)?;
        Some(
            run.pipes
                .read(cursor, max_bytes_per_stream, run.exit.as_ref()),
        )
    }

    /// Check completion without reading output or waiting for a running worker.
    /// None means unknown run; Some(None) means still running.
    pub fn status(&mut self, id: RunId) -> Option<Option<Exit>> {
        let run = self.runs.get_mut(&id)?;
        run.collect(false);
        Some(run.exit.clone())
    }

    /// Request cancellation. Only the worker can confirm a terminal outcome.
    pub fn stop(&mut self, id: RunId) -> bool {
        let Some(run) = self.runs.get_mut(&id) else {
            return false;
        };
        run.collect(false);
        run.exit.is_none() && run.halt()
    }

    /// Join a workflow command outside the UI thread. A service ends only
    /// once it has been stopped.
    pub fn wait(&mut self, id: RunId) -> Option<Snapshot> {
        self.runs.get_mut(&id).map(|run| run.snapshot(true))
    }

    /// Release retained output only after completion and the last detach.
    pub fn forget(&mut self, id: RunId) -> bool {
        let Some(run) = self.runs.get_mut(&id) else {
            return false;
        };
        run.collect(false);
        if !run.views.is_empty() || run.exit.is_none() {
            return false;
        }
        self.runs.remove(&id);
        true
    }
}
