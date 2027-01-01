use std::collections::{BTreeSet, VecDeque};

mod part_session;
pub mod parts;

use chirograph::{AdvertisedAction, CapabilityProfile, IntentResult, ProjectionSession};
use sceno::InstanceId;

use crate::action_draft::{ActionDraft, ActionDraftTarget};
use crate::core::{Outcome, Progress};
use crate::driver::{Advance, SessionDriver};
use crate::{
    AcceptedLabelUpdate, AccessibilityTree, ClientState, LocalActionError, LocalActions,
    MountedScene,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteOp {
    Discover,
    Mount,
    Resnapshot,
    Invoke,
    Poll,
    Resume,
    Query,
    Parts,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryRead {
    pub query: String,
    pub variables: Vec<String>,
    pub rows: Vec<chirograph::QueryRow>,
    pub done: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActionForm {
    pub status: String,
    pub count: u32,
    pub draft: Option<ActionDraft>,
    pub target: Option<ActionDraftTarget>,
}

impl ActionForm {
    pub fn new(status: impl Into<String>) -> Self {
        Self {
            status: status.into(),
            ..Self::default()
        }
    }

    pub fn close(&mut self) {
        self.draft = None;
        self.target = None;
    }

    pub fn open_action(
        &mut self,
        session: ProjectionSession,
        target: InstanceId,
        action: AdvertisedAction,
        observed: (scenotime::SceneEpoch, scenotime::Revision),
    ) -> bool {
        let bounded = action.input_form.is_some();
        if bounded {
            self.status = format!("Choose values · {}", action.label);
        }
        self.draft = Some(ActionDraft::new(action));
        self.target = Some(ActionDraftTarget {
            session,
            target,
            observed_epoch: observed.0,
            observed_revision: observed.1,
        });
        bounded
    }

    pub fn open_first_bounded(
        &mut self,
        client: &ClientState,
        session: &ProjectionSession,
        profile: &CapabilityProfile,
    ) {
        let Some((observed_epoch, observed_revision)) = client
            .mounted(session)
            .map(|mounted| (mounted.scene.epoch, mounted.scene.revision))
        else {
            self.status = "Failed · remote projection is not mounted".to_string();
            return;
        };
        let Some(mounted) = client.mounted(session) else {
            return;
        };
        if mounted.status != chirograph::SessionStatus::Live {
            self.status = "Failed · remote projection is not live".into();
            return;
        }
        let folds = mounted.scene.fold_effect();
        let mut count = 0;
        let Some((target, action)) =
            mounted
                .scene
                .active_items_in_order()
                .into_iter()
                .find_map(|(target, _)| {
                    if folds.is_hidden(target) {
                        return None;
                    }
                    let offers = client.offers_for(session, target)?;
                    let offer = offers.iter().find(|o| profile.supports(o.requires))?;
                    count += offer.semantics.actions.len();
                    offer
                        .semantics
                        .actions
                        .iter()
                        .find(|a| a.input_form.is_some())
                        .cloned()
                        .map(|a| (target, a))
                })
        else {
            self.status = format!("{count} remote action(s) advertised");
            return;
        };
        self.status = format!("Choose values · {}", action.label);
        self.draft = Some(ActionDraft::new(action));
        self.target = Some(ActionDraftTarget {
            session: session.clone(),
            target,
            observed_epoch,
            observed_revision,
        });
    }

    pub fn choose(&mut self, field: &str, value: &str) {
        let Some(draft) = self.draft.as_mut() else {
            self.status = "Failed · no remote action draft is open".to_string();
            return;
        };
        self.status = match draft.choose(field, value) {
            Ok(()) => format!("Selected {field}"),
            Err(error) => format!("Choose values · {error}"),
        };
    }
}

pub fn advertised_actions(
    client: &ClientState,
    session: &ProjectionSession,
    profile: &CapabilityProfile,
) -> Vec<(InstanceId, AdvertisedAction)> {
    let Ok(tree) = client.accessibility_tree(session, profile) else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    tree.children
        .iter()
        .flat_map(|item| {
            item.actions
                .iter()
                .cloned()
                .map(move |action| (item.instance, action))
        })
        .filter(|(_, action)| seen.insert(action.intent.0.clone()))
        .collect()
}

pub fn card_labels(
    client: &ClientState,
    session: &ProjectionSession,
    profile: &CapabilityProfile,
) -> Vec<String> {
    client
        .accessibility_tree(session, profile)
        .map(|tree| tree.children.into_iter().map(|item| item.label).collect())
        .unwrap_or_default()
}

pub struct RemoteSession {
    driver: SessionDriver,
    profile: CapabilityProfile,
    pending: Option<RemoteOp>,
    resume_before: Option<u64>,
    session: Option<ProjectionSession>,
    status: String,
    link_busy: bool,
    closing: bool,
    transport_failed: bool,
    rejoins: u32,
    last_resume: String,
    pub form: ActionForm,
    outbox: VecDeque<Vec<u8>>,
    events: Vec<String>,
    query: Option<QueryRead>,
    query_total: Option<u64>,
    parts: part_session::PartSession,
}

impl RemoteSession {
    pub fn new(profile: CapabilityProfile) -> Self {
        Self {
            driver: SessionDriver::new(profile.clone()),
            profile,
            pending: None,
            resume_before: None,
            session: None,
            status: "discovering".to_string(),
            link_busy: false,
            closing: false,
            transport_failed: false,
            rejoins: 0,
            last_resume: String::new(),
            form: ActionForm::new("Ready"),
            outbox: VecDeque::new(),
            events: Vec::new(),
            query: None,
            query_total: None,
            parts: Default::default(),
        }
    }

    pub fn querying(profile: CapabilityProfile, query: impl Into<String>) -> Self {
        let mut session = Self::new(profile);
        session.query = Some(QueryRead {
            query: query.into(),
            ..QueryRead::default()
        });
        session
    }

    pub fn query_read(&self) -> Option<&QueryRead> {
        self.query.as_ref()
    }

    pub fn driver(&self) -> &SessionDriver {
        &self.driver
    }

    pub fn profile(&self) -> &CapabilityProfile {
        &self.profile
    }

    pub fn client(&self) -> Option<&ClientState> {
        self.driver.core().map(|core| core.client())
    }

    pub fn session(&self) -> Option<&ProjectionSession> {
        self.session.as_ref()
    }

    pub fn mounted(&self) -> Option<&MountedScene> {
        self.client()?.mounted(self.session.as_ref()?)
    }

    pub fn snapshot_generation(&self) -> u64 {
        self.client().map_or(0, ClientState::snapshot_generation)
    }

    pub fn accepted_label_update(&self) -> Option<&AcceptedLabelUpdate> {
        self.client()?.accepted_label_update(self.session()?)
    }

    pub fn revision(&self) -> Option<u64> {
        self.client()?
            .acknowledgement(self.session.as_ref()?)
            .map(|ack| ack.revision.0)
    }

    pub fn generation(&self) -> Option<u64> {
        self.mounted()
            .map(|mounted| mounted.scene.tables.generation)
    }

    pub fn pending(&self) -> Option<RemoteOp> {
        self.pending
    }

    pub fn in_flight(&self) -> bool {
        self.link_busy
            || self.pending.is_some()
            || self.driver.is_awaiting()
            || self.driver.queued_notices() > 0
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    pub fn last_resume(&self) -> &str {
        &self.last_resume
    }

    pub fn rejoins(&self) -> u32 {
        self.rejoins
    }

    pub fn is_closing(&self) -> bool {
        self.closing
    }

    pub fn label(&self) -> String {
        match self.mounted() {
            Some(mounted) => format!(
                "Remote projection · {} objects · revision {}",
                mounted.scene.tables.items.len(),
                mounted.scene.revision.0
            ),
            None => format!("Remote projection · {}", self.status),
        }
    }

    pub fn selection(&self) -> (String, String) {
        let label = self
            .driver
            .core()
            .map(|core| core.descriptor().label.clone())
            .unwrap_or_else(|| "joining".to_string());
        let address = self
            .session
            .as_ref()
            .map(|session| session.0.clone())
            .unwrap_or_default();
        (label, address)
    }

    pub fn actions(&self) -> Vec<(InstanceId, AdvertisedAction)> {
        match (self.client(), self.session.as_ref()) {
            (Some(client), Some(session)) => advertised_actions(client, session, &self.profile),
            _ => Vec::new(),
        }
    }

    pub fn accessibility_tree_with(&self, local: &dyn LocalActions) -> Option<AccessibilityTree> {
        let (client, session) = (self.client()?, self.session.as_ref()?);
        client
            .accessibility_tree_with(session, &self.profile, local)
            .ok()
    }

    pub fn invoke_local(
        &self,
        instance: InstanceId,
        intent: &chirograph::IntentReference,
        local: &mut dyn LocalActions,
    ) -> Result<bool, LocalActionError> {
        let (Some(client), Some(session)) = (self.client(), self.session.as_ref()) else {
            return Err(LocalActionError::UnknownSession);
        };
        client.invoke_local(session, instance, intent, local)
    }

    pub fn card_labels(&self) -> Vec<String> {
        match (self.client(), self.session.as_ref()) {
            (Some(client), Some(session)) => card_labels(client, session, &self.profile),
            _ => Vec::new(),
        }
    }

    pub fn take_outgoing(&mut self) -> Vec<Vec<u8>> {
        self.outbox.drain(..).collect()
    }

    pub fn take_events(&mut self) -> Vec<String> {
        std::mem::take(&mut self.events)
    }

    pub fn joined(&mut self) {
        self.transport_failed = false;
        self.status = "discovering".to_string();
        self.events.push("remote-joined".to_string());
        self.begin_discovery();
    }

    pub fn set_status(&mut self, status: impl Into<String>) {
        self.status = status.into();
    }

    pub fn disconnect(&mut self) {
        self.closing = true;
        self.transport_failed = false;
        self.terminal_cleanup();
        self.link_busy = true;
        self.status = "disconnecting".to_string();
        self.events.push("remote-disconnect".to_string());
    }

    pub fn channel_closed(&mut self) {
        self.terminal_cleanup();
        if !self.transport_failed {
            self.status = if self.closing {
                "disconnected".to_string()
            } else {
                "closed: the host closed the channel".to_string()
            };
        }
        self.link_busy = false;
        self.events.push("remote-channel-closed".to_string());
    }

    pub fn link_failed(&mut self, error: impl std::fmt::Display) {
        self.terminal_cleanup();
        if !self.transport_failed {
            self.transport_failed = true;
            self.fail(error);
        }
    }

    pub fn reconnecting(&mut self) {
        self.transport_failed = false;
        self.link_busy = true;
        self.status = "reconnecting".to_string();
        self.events.push("remote-reconnect".to_string());
    }

    pub fn rejoined(&mut self) {
        self.terminal_cleanup();
        self.closing = false;
        self.transport_failed = false;
        self.rejoins += 1;
        self.last_resume.clear();
        self.link_busy = false;
        self.status = "rediscovering".to_string();
        self.events.push("remote-rejoined".to_string());
        self.begin_discovery();
    }

    pub fn nudging(&mut self) {
        self.link_busy = true;
        self.events.push("remote-nudge".to_string());
    }

    pub fn nudged(&mut self, result: Result<String, String>) {
        self.link_busy = false;
        match result {
            Ok(revision) => {
                let revision = revision.trim();
                self.form.status = format!("Nudged · host at revision {revision}");
                self.events
                    .push(format!("remote-nudged revision {revision}"));
            },
            Err(error) => self.fail(format!("nudge: {error}")),
        }
    }

    pub fn fail(&mut self, error: impl std::fmt::Display) {
        self.parts = Default::default();
        self.pending = None;
        self.status = format!("error: {error}");
        self.form.status = format!("Failed · remote: {error}");
        self.events.push(format!("remote-error {error}"));
    }

    fn refuse(&mut self, error: String) {
        if self.pending.is_none() {
            return self.fail(error);
        }
        self.form.status = format!("Failed · remote: {error}");
        self.events.push(format!("remote-error {error}"));
    }

    pub fn on_item(&mut self, item: &[u8]) {
        let advance = self.driver.on_item(item);
        self.carry(advance);
    }

    pub fn invoke_action(&mut self, index: usize) {
        let Some((target, action)) = self.actions().into_iter().nth(index) else {
            self.form.status = format!("Failed · no remote action #{index}");
            return;
        };
        let Some((session, ack)) = self.session.clone().and_then(|session| {
            let ack = self.client()?.acknowledgement(&session)?;
            Some((session, ack))
        }) else {
            self.form.status = "Failed · remote projection is not acknowledged".to_string();
            return;
        };
        if !self
            .form
            .open_action(session, target, action, (ack.epoch, ack.revision))
        {
            self.submit_draft();
        }
    }

    pub fn open_first_bounded(&mut self) {
        let (Some(client), Some(session)) = (self.driver.core().map(|c| c.client()), &self.session)
        else {
            self.form.status = "Failed · remote projection is not mounted".to_string();
            return;
        };
        self.form.open_first_bounded(client, session, &self.profile);
    }

    pub fn submit_draft(&mut self) {
        let Some(target) = self.form.target.clone() else {
            self.form.status = "Failed · no remote action draft target is open".to_string();
            return;
        };
        let Some(draft) = self.form.draft.as_mut() else {
            self.form.status = "Failed · no remote action draft is open".to_string();
            return;
        };
        if let Err(error) = draft.invocation(&target) {
            self.form.status = format!("Choose required values · {error}");
            return;
        }
        let Some(core) = self.driver.core_mut() else {
            self.form.status = "Failed · remote link is not discovered".to_string();
            return;
        };
        let progress = core.submit_action_draft(&target, draft);
        let label = draft.action().label.clone();
        if self.begin(RemoteOp::Invoke, progress) {
            self.form.count = self.form.count.saturating_add(1);
            self.form.status = format!("Invoking · {label}");
        }
    }

    fn begin_discovery(&mut self) {
        let advance = self.driver.discover();
        self.start(RemoteOp::Discover, advance);
    }

    fn terminal_cleanup(&mut self) {
        self.parts = Default::default();
        self.pending = None;
        self.resume_before = None;
        self.link_busy = false;
        self.outbox.clear();
        self.driver.disconnect();
    }

    fn begin(&mut self, op: RemoteOp, progress: Result<Progress<Outcome>, String>) -> bool {
        let advance = progress.and_then(|progress| self.driver.begin(progress));
        self.start(op, advance)
    }

    fn start(&mut self, op: RemoteOp, advance: Result<Advance, String>) -> bool {
        match advance {
            Ok(advance) => {
                self.pending = Some(op);
                self.carry(Ok(advance));
                true
            },
            Err(error) => {
                self.refuse(error);
                false
            },
        }
    }

    fn carry(&mut self, advance: Result<Advance, String>) {
        match advance {
            Ok(Advance::Send(item)) => self.outbox.push_back(item),
            Ok(Advance::Done(outcome)) => {
                self.finish(outcome);
                self.drain_bells();
            },
            Ok(Advance::Noted) => self.drain_bells(),
            Err(error) => self.fail(error),
        }
    }

    fn poll_progress(&mut self) -> Result<Progress<Outcome>, String> {
        self.driver
            .core_mut()
            .map(|core| core.poll())
            .ok_or_else(|| "not discovered".to_string())
    }

    fn finish(&mut self, outcome: Outcome) {
        let op = self.pending.take();
        self.events.push(format!("remote-done {op:?}"));
        match (op, outcome) {
            (Some(RemoteOp::Discover), Outcome::Descriptor(descriptor)) => {
                self.status = format!("discovered · {}", descriptor.label);
                if self.session.is_some() {
                    self.status = "resuming".to_string();
                    self.resume_before = self.revision();
                    let progress = match (self.driver.core_mut(), self.session.clone()) {
                        (Some(core), Some(session)) => core.resume_session(&session),
                        _ => Err("not mounted".to_string()),
                    };
                    self.begin(RemoteOp::Resume, progress);
                } else if let Some(read) = &mut self.query {
                    read.rows.clear();
                    read.variables.clear();
                    read.done = false;
                    self.query_total = None;
                    let request = chirograph::QueryRequest::first(
                        ProjectionSession("query".into()),
                        read.query.clone(),
                    );
                    self.ask(request);
                } else {
                    let progress = self
                        .driver
                        .core_mut()
                        .ok_or_else(|| "not discovered".to_string())
                        .and_then(|core| core.mount(0));
                    self.begin(RemoteOp::Mount, progress);
                }
            },
            (Some(RemoteOp::Query), Outcome::QueryPage(page)) => {
                let Some(read) = &mut self.query else {
                    self.fail("a query page arrived without a read");
                    return;
                };
                let request =
                    chirograph::QueryRequest::first(page.session.clone(), read.query.clone());
                let next = request.next(&page);
                if let Err(reason) =
                    page.append_to(&mut read.variables, &mut read.rows, &mut self.query_total)
                {
                    self.fail(reason);
                    return;
                }
                read.done = next.is_none();
                match next {
                    Some(request) => self.ask(request),
                    None => {
                        let rows = read.rows.len();
                        self.status = format!("answered · {rows} row(s)");
                    },
                }
            },
            (Some(RemoteOp::Mount), Outcome::Mounted(session)) => {
                self.session = Some(session);
                self.status = "open".to_string();
            },
            (Some(RemoteOp::Resnapshot), Outcome::Resnapshotted) => {
                let revision = self.revision().unwrap_or_default();
                self.form.status = format!("{} · revision after {revision}", self.form.status);
            },
            (Some(RemoteOp::Invoke), Outcome::Intent(result)) => {
                self.form.close();
                match *result {
                    IntentResult::Accepted => {
                        self.form.status = format!("Accepted · {} invocation(s)", self.form.count);
                        let progress = self.poll_progress();
                        self.begin(RemoteOp::Poll, progress);
                    },
                    IntentResult::Rejected { reason } => {
                        self.form.status = format!("Rejected · {reason}");
                        let progress = match (self.driver.core_mut(), self.session.clone()) {
                            (Some(core), Some(session)) => core.resnapshot(&session),
                            _ => Err("not mounted".to_string()),
                        };
                        self.begin(RemoteOp::Resnapshot, progress);
                    },
                    IntentResult::Stale {
                        current_revision, ..
                    } => {
                        self.form.status =
                            format!("Stale · host at {} · reopen the action", current_revision.0);
                    },
                }
            },
            (Some(RemoteOp::Poll), Outcome::Changed(_) | Outcome::Descriptor(_)) => {},
            (Some(RemoteOp::Resume), Outcome::Changed(changed)) => {
                self.status = "open".to_string();
                let after = self.revision().unwrap_or_default();
                let before = self
                    .resume_before
                    .take()
                    .map(|revision| revision.to_string())
                    .unwrap_or_else(|| "?".to_string());
                if changed || self.last_resume.is_empty() {
                    self.last_resume = if changed {
                        format!("updated · {before} → {after}")
                    } else {
                        format!("already current at {after}")
                    };
                }
                self.parts_after_notice();
            },
            (Some(RemoteOp::Parts), outcome) => {
                if let Err(e) = self.finish_parts(outcome) {
                    self.fail(e);
                }
            },
            (op, outcome) => self.fail(format!("unexpected answer to {op:?}: {outcome:?}")),
        }
    }

    fn ask(&mut self, request: chirograph::QueryRequest) {
        self.status = "querying".to_string();
        let progress = self
            .driver
            .core_mut()
            .map(|core| core.query(request.accepting_fragments()))
            .ok_or_else(|| "not discovered".to_string());
        self.begin(RemoteOp::Query, progress);
    }

    fn drain_bells(&mut self) {
        if self.pending.is_some() {
            return;
        }
        let Some(notice) = self.driver.take_notice() else {
            return;
        };
        self.resume_before = self
            .client()
            .and_then(|client| client.acknowledgement(&notice.session))
            .map(|ack| ack.revision.0);
        let revision = notice.revision.0;
        let progress = self
            .driver
            .core_mut()
            .ok_or_else(|| "not discovered".to_string())
            .and_then(|core| core.resume_from_notice(notice));
        self.events.push(format!("remote-bell revision {revision}"));
        self.begin(RemoteOp::Resume, progress);
    }
}

#[cfg(test)]
mod tests;
