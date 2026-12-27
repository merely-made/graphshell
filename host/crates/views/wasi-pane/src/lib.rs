//! Graphshell's retained native view of a WASI command. The host owns the
//! workspace, the pane model owns its view, and the renderer owns neither.
mod check;
#[cfg(feature = "desktop")]
pub mod desktop;
mod view;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use cambium::TextInput;
pub use check::Report;
use check::{Checked, Ticket};
pub use view::{CSS, Element, render};
pub use wasi_host::{Binding, Budget, Close, ClosePolicy, Exit, Hash, Identity, Inputs, RunId};
use wasi_host::{RunBook, Snapshot, ViewId};

type Admission = dyn Fn(&Identity, &Inputs) -> bool;
type Save = dyn Fn(&Path, Binding) -> Result<(), String>;

struct Host {
    runs: RefCell<RunBook>,
    budget: Budget,
    admit: Box<Admission>,
    read: Box<dyn Fn(&Identity) -> bool>,
    save: RefCell<Option<Rc<Save>>>,
}

/// Keep this handle in the owning workspace across renderer and window changes.
#[derive(Clone)]
pub struct Workspace(Rc<Host>);

impl Workspace {
    pub fn new(
        budget: Budget,
        admit: impl Fn(&Identity, &Inputs) -> bool + 'static,
        read: impl Fn(&Identity) -> bool + 'static,
    ) -> Self {
        Self(Rc::new(Host {
            runs: RefCell::new(RunBook::default()),
            budget,
            admit: Box::new(admit),
            read: Box::new(read),
            save: RefCell::new(None),
        }))
    }

    /// Install host-owned persistence for this workspace. A save
    /// stores the comparison key only, never the runtime inputs or grants.
    pub fn set_save(&self, save: impl Fn(&Path, Binding) -> Result<(), String> + 'static) {
        self.0.save.replace(Some(Rc::new(save)));
    }

    /// The caller has already obtained permission to read this local file.
    pub fn open(&self, path: PathBuf, inputs: Inputs) -> Pane {
        let mut pane = Pane::new(self.clone(), path, inputs);
        pane.check(None);
        pane
    }

    /// Explicit user activation only. Restore uses attach, never this method.
    pub fn launch_saved(&self, path: PathBuf, inputs: Inputs, key: Binding) -> Pane {
        let mut pane = Pane::new(self.clone(), path, inputs);
        pane.check(Some(key));
        pane
    }

    /// Live references are process-local. Never try to reconstruct a lost
    /// execution from its source file, even if the file is unchanged.
    pub fn attach(&self, run: RunId) -> Option<Pane> {
        let mut runs = self.0.runs.borrow_mut();
        let mut identity = None;
        let view = runs.attach(run, |id| {
            if !(self.0.read)(id) {
                return false;
            }
            identity = Some(id.clone());
            true
        })?;
        let mut pane = Pane::new(self.clone(), PathBuf::new(), Inputs::default());
        pane.attached_identity = identity;
        pane.inputs.live_stdin = runs.input_open(view);
        pane.view = Some(view);
        Some(pane)
    }

    pub fn runs(&self) -> Vec<RunId> {
        self.0
            .runs
            .borrow()
            .runs()
            .filter(|(_, id)| (self.0.read)(id))
            .map(|(id, _)| id)
            .collect()
    }

    pub fn forget(&self, run: RunId) -> bool {
        self.0.runs.borrow_mut().forget(run)
    }
}

#[derive(Default)]
struct Tail {
    bytes: Vec<u8>,
    omitted: usize,
}

impl Tail {
    // Display only. RunBook retains the independently bounded original bytes.
    const MAX: usize = 16 * 1024;

    fn extend(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
        let excess = self.bytes.len().saturating_sub(Self::MAX);
        self.omitted += excess;
        self.bytes.drain(..excess);
    }
}

#[derive(Default)]
struct Output {
    out: Tail,
    err: Tail,
    exit: Option<Exit>,
    full: bool,
}

impl Output {
    fn append(&mut self, part: Snapshot) -> bool {
        let changed = !part.stdout.is_empty()
            || !part.stderr.is_empty()
            || part.exit != self.exit
            || part.at_capacity != self.full;
        self.out.extend(&part.stdout);
        self.err.extend(&part.stderr);
        self.exit = part.exit;
        self.full = part.at_capacity;
        changed
    }
}

/// The pane model is intentionally not Clone. A duplicate attaches a new
/// view using Workspace::attach; a move transfers this same model.
pub struct Pane {
    host: Workspace,
    path: PathBuf,
    report: Option<Report>,
    attached_identity: Option<Identity>,
    inputs: Inputs,
    ticket: Option<Ticket>,
    view: Option<ViewId>,
    output: Output,
    notice: String,
    expanded: bool,
    eof: bool,
    stopping: bool,
    closed: bool,
    confirming: bool,
    detached: Option<RunId>,
    policy: ClosePolicy,
    field: TextInput,
    unsent: Vec<u8>,
}

impl Pane {
    fn new(host: Workspace, path: PathBuf, inputs: Inputs) -> Self {
        Self {
            host,
            path,
            inputs,
            report: None,
            attached_identity: None,
            ticket: None,
            view: None,
            output: Output::default(),
            notice: String::new(),
            expanded: false,
            eof: false,
            stopping: false,
            closed: false,
            confirming: false,
            detached: None,
            policy: ClosePolicy::Ask,
            field: TextInput::new(""),
            unsent: Vec::new(),
        }
    }

    pub fn report(&self) -> Option<&Report> {
        self.report.as_ref()
    }
    pub fn run_id(&self) -> Option<RunId> {
        self.view.map(|v| v.run)
    }
    pub fn exit(&self) -> Option<&Exit> {
        self.output.exit.as_ref()
    }
    /// Retained display tail and count of preceding bytes omitted from this view.
    pub fn stdout(&self) -> (&[u8], usize) {
        (&self.output.out.bytes, self.output.out.omitted)
    }
    /// Diagnostics have their own cursor and never enter the result stream.
    pub fn stderr(&self) -> (&[u8], usize) {
        (&self.output.err.bytes, self.output.err.omitted)
    }
    pub fn notice(&self) -> &str {
        &self.notice
    }
    pub fn field(&self) -> &TextInput {
        &self.field
    }
    pub fn field_mut(&mut self) -> &mut TextInput {
        &mut self.field
    }

    pub fn busy(&self) -> bool {
        self.ticket.is_some() || (self.view.is_some() && self.exit().is_none())
    }

    pub fn set_close_policy(&mut self, policy: ClosePolicy) {
        self.policy = policy;
    }

    /// Only an existing, currently authorized run can replace a closed view.
    /// Opening the program again is a separate inspection.
    pub fn reattach(&mut self) -> bool {
        let Some(run) = self.detached else {
            return false;
        };
        let mut runs = self.host.0.runs.borrow_mut();
        let Some(view) = runs.attach(run, &self.host.0.read) else {
            self.notice = "This run is gone or permission to view it has changed.".into();
            return false;
        };
        self.output = Output::default();
        self.eof = !runs.input_open(view);
        self.view = Some(view);
        self.closed = false;
        self.detached = None;
        self.notice.clear();
        true
    }

    fn runnable(&self) -> bool {
        self.report
            .as_ref()
            .is_some_and(|r| r.unavailable.is_none())
    }

    pub fn binding(&self) -> Option<Binding> {
        let report = self.report.as_ref()?;
        report
            .unavailable
            .is_none()
            .then(|| Binding::for_inputs(&report.identity, &self.inputs))
    }

    fn check(&mut self, dispatch: Option<Binding>) {
        if self.busy() || self.closed || self.path.as_os_str().is_empty() {
            return;
        }
        self.notice.clear();
        match Ticket::start(
            self.path.clone(),
            dispatch.map(|key| (key, self.inputs.clone())),
        ) {
            Ok(ticket) => self.ticket = Some(ticket),
            Err(reason) => self.notice = reason,
        }
    }

    /// One explicit dispatch. The worker reopens the file, but the binding
    /// comes from the bytes actually shown to the user.
    pub fn run(&mut self) {
        if let Some(key) = self.binding() {
            self.check(Some(key));
        }
    }

    fn checked(&mut self, checked: Checked, dispatch: Option<(Binding, Inputs)>) {
        if self
            .report
            .as_ref()
            .is_some_and(|old| old.identity != checked.report.identity)
        {
            self.clear_previous();
        }
        self.report = Some(checked.report);
        let (Some(command), Some((key, inputs))) = (checked.command, dispatch) else {
            return;
        };
        let host = &self.host.0;
        if !(host.read)(command.identity()) {
            self.notice = "Permission to view this run was withdrawn.".into();
            return;
        }
        let mut runs = host.runs.borrow_mut();
        match runs.launch(command, key, inputs, host.budget, &host.admit) {
            Err(e) => self.notice = e.to_string(),
            Ok(run) => {
                if let Some(previous) = self.view.take() {
                    runs.close(previous, ClosePolicy::KeepLocal);
                    runs.forget(previous.run);
                }
                // Read access was checked above, in the same UI turn.
                self.view = runs.attach(run, |_| true);
                self.output = Output::default();
                self.field = TextInput::new("");
                self.unsent.clear();
                self.eof = false;
                self.stopping = false;
            },
        }
    }

    // A different (or missing) program must never acquire the last result.
    fn clear_previous(&mut self) {
        if let Some(view) = self.view.take() {
            let mut runs = self.host.0.runs.borrow_mut();
            runs.close(view, ClosePolicy::KeepLocal);
            runs.forget(view.run);
            self.output = Output::default();
            self.stopping = false;
        }
    }

    /// Poll only while busy, on the UI thread. Returns whether to rebuild.
    pub fn poll(&mut self) -> bool {
        if self.closed {
            return false;
        }
        let mut changed = false;
        if let Some(result) = self.ticket.as_ref().and_then(Ticket::take_result) {
            let dispatch = self.ticket.take().and_then(|t| t.dispatch);
            match result {
                Ok(checked) => self.checked(checked, dispatch),
                Err(reason) => {
                    self.clear_previous();
                    self.report = None;
                    self.notice = reason;
                },
            }
            changed = true;
        }
        if let Some(view) = self.view
            && self.output.exit.is_none()
        {
            let mut runs = self.host.0.runs.borrow_mut();
            if self.inputs.live_stdin && !self.eof && !runs.input_open(view) {
                self.eof = true;
                changed = true;
            }
            if let Some(part) = runs.read_next(view, Tail::MAX) {
                changed |= self.output.append(part);
                if self.output.exit.is_some() {
                    self.confirming = false;
                }
            }
        }
        changed
    }

    pub fn stop(&mut self) {
        if self.ticket.take().is_some() {
            self.notice = "Check cancelled.".into();
        } else if let Some(id) = self.run_id()
            && self.host.0.runs.borrow_mut().stop(id)
        {
            self.stopping = true;
        }
    }

    /// On Choose the pane stays open. Call again with the user's choice;
    /// RunBook rechecks whether this is still the last view.
    pub fn close(&mut self, policy: ClosePolicy) -> Close {
        if self.closed {
            return Close::Closed;
        }
        let mut result = Close::Closed;
        if let Some(view) = self.view {
            let mut runs = self.host.0.runs.borrow_mut();
            result = runs.close(view, policy).unwrap_or(Close::Closed);
            if result == Close::Choose {
                self.confirming = true;
                return result;
            }
            self.detached = Some(view.run);
        }
        self.confirming = false;
        self.stopping |= result == Close::StopRequested;
        self.field = TextInput::new("");
        self.unsent.clear();
        self.output = Output::default();
        self.notice.clear();
        self.closed = true;
        self.ticket = None;
        self.view = None;
        result
    }
}

impl Drop for Pane {
    fn drop(&mut self) {
        // Dropping an observer isn't permission to stop a live execution.
        self.close(ClosePolicy::KeepLocal);
    }
}
