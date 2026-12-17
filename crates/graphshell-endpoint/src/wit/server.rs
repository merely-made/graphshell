// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Serving a complete endpoint through the generated handler.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Display;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use chirograph::envelope::{self, Enveloped};
use chirograph::{
    CarrierFailure, CarrierNotice, FailureKind, IntentInvocation, ProjectionRequest,
    ProjectionSession, QueryRequest, ResourceChunkRequest, ResourceRequest, ResumeReply,
    ResumeRequest, RetainedPagesRequest, Revision, SceneEpoch, SessionOpen, SessionOpened,
    SessionStatus,
};
use sceno::InstanceId;
use script_wire::Serve;

use super::bindings::{Handler, Session, dispatch};
use super::{Failure, Notice, capped, convert};
use crate::values::projections as w;
use crate::{
    IntentSink, PresentationSource, ProjectionCatalog, ProjectionNoticeSource, ProjectionSource,
    ResumableProjectionSource,
};

/// Admission and authority for the sessions a server opens.
pub trait SessionGate {
    /// Admit an Open: the session's id, derived from the channel's
    /// admission, and the reply.
    fn open(&mut self, open: SessionOpen) -> Result<(ProjectionSession, SessionOpened), Failure>;
    /// Admit an Open on the guest mounted at `mount`. Refused unless the gate says
    /// otherwise, so admission to an endpoint is not admission to what it mounts.
    fn open_mount(
        &mut self,
        mount: &str,
        _open: SessionOpen,
    ) -> Result<(ProjectionSession, SessionOpened), Failure> {
        Err(Failure::Refused(format!(
            "no session is admitted to {mount}"
        )))
    }
    /// Recheck the session's authority before a call discloses anything
    /// (D13): a lapse is `revoked` or `expired`.
    fn recheck(&mut self, session: &ProjectionSession) -> Result<(), Failure>;
    /// Wake `waker` when the session's authority lapses, at once if it already has.
    /// `false`, the default, is a gate that cannot; a wait then rechecks on a timer.
    fn wake_on_lapse(&mut self, _session: &ProjectionSession, _waker: &Waker) -> bool {
        false
    }
    /// The session closed: dropped, or its channel ended.
    fn closed(&mut self, _session: &ProjectionSession) {}
}

struct Opened {
    id: ProjectionSession,
    notices: VecDeque<Notice>,
    suspended: bool,
}

/// An endpoint and its gate behind the generated handler. Handles are
/// minted per server, so a handle from another channel names nothing here.
pub struct WitServer<E, G> {
    pub endpoint: E,
    pub gate: G,
    sessions: BTreeMap<u64, Opened>,
    next: u64,
    /// The waits to wake when a notice may be theirs.
    waiting: Vec<Waker>,
    /// How often a wait looks again when the endpoint or the gate cannot wake it.
    pub notice_poll: Duration,
    polls: u64,
}

impl<E, G> WitServer<E, G> {
    pub fn new(endpoint: E, gate: G) -> Self {
        Self {
            endpoint,
            gate,
            sessions: BTreeMap::new(),
            next: 1,
            waiting: Vec::new(),
            notice_poll: Duration::from_millis(5),
            polls: 0,
        }
    }

    /// The sessions still open.
    pub fn open_sessions(&self) -> usize {
        self.sessions.len()
    }

    /// How many times a notice wait has set a timer for want of a wakeup.
    pub fn notice_polls(&self) -> u64 {
        self.polls
    }

    fn wake_waits(&mut self) {
        self.waiting.drain(..).for_each(Waker::wake);
    }
}

/// Serve `server` on one channel until the consumer hangs up, then close
/// every session the channel opened (D19). A call in flight when the channel
/// breaks reaches the consumer as a disconnect.
pub fn serve<E, G>(server: &mut WitServer<E, G>, channel: impl Serve) -> std::io::Result<()>
where
    WitServer<E, G>: Handler,
    G: SessionGate,
{
    let ended = channel.serve(|frame| dispatch(server, frame));
    for (_, opened) in std::mem::take(&mut server.sessions) {
        server.gate.closed(&opened.id);
    }
    ended
}

/// An endpoint's typed failure in WIT's terms: a lapse keeps its status
/// (D20), and a disconnect beyond this server stays a disconnect.
fn crossed(f: CarrierFailure) -> Failure {
    match f.kind {
        FailureKind::Lapsed(SessionStatus::Revoked) => Failure::Revoked,
        FailureKind::Lapsed(SessionStatus::Expired) => Failure::Expired,
        FailureKind::Disconnected | FailureKind::Lapsed(SessionStatus::Disconnected) => {
            Failure::Disconnected(f.message)
        },
        FailureKind::Lapsed(_) | FailureKind::Refused => Failure::Refused(f.message),
    }
}

fn handle_of(session: &Session) -> Option<u64> {
    session.0.as_slice().try_into().ok().map(u64::from_le_bytes)
}

fn sealed<P: Enveloped>(payload: &P) -> Result<w::Envelope, Failure> {
    envelope::seal(payload).map_err(|e| Failure::Malformed(e.to_string()))
}

/// Refuse an endpoint's answer for another session: the reply does not name one, so the
/// consumer could not tell.
fn for_session(asked: &ProjectionSession, answered: &ProjectionSession) -> Result<(), Failure> {
    if asked == answered {
        return Ok(());
    }
    Err(Failure::Refused(format!(
        "the endpoint answered for session {}, not {}",
        answered.0, asked.0
    )))
}

impl<E, G> WitServer<E, G>
where
    E: ProjectionNoticeSource,
    E::Error: Display,
    G: SessionGate,
{
    /// The session behind a handle, after its authority is rechecked.
    fn admitted(&mut self, s: &Session) -> Result<&mut Opened, Failure> {
        let handle =
            handle_of(s).ok_or_else(|| Failure::Refused("malformed session handle".into()))?;
        let opened = self
            .sessions
            .get_mut(&handle)
            .ok_or_else(|| Failure::Refused("no such session".into()))?;
        self.gate.recheck(&opened.id)?;
        Ok(opened)
    }

    /// [`admitted`](Self::admitted), for a call that takes a suspended session up again.
    fn admit(&mut self, s: &Session) -> Result<ProjectionSession, Failure> {
        let opened = self.admitted(s)?;
        opened.suspended = false;
        Ok(opened.id.clone())
    }

    /// Move the endpoint's notices into their sessions' queues, asking on behalf of one.
    fn collect_notices(&mut self, id: &ProjectionSession) -> Result<(), Failure> {
        while let Some(n) = self
            .endpoint
            .poll_notice_for(id)
            .map_err(|e| crossed(<E as ProjectionNoticeSource>::failure(&e)))?
        {
            self.queue(n);
        }
        Ok(())
    }

    fn queue(&mut self, n: CarrierNotice) {
        if let Some(o) = self.sessions.values_mut().find(|o| o.id == n.session) {
            o.notices.push_back(Notice {
                epoch: n.epoch.0,
                revision: n.revision.0,
            });
            self.wake_waits();
        }
    }

    /// One look for the session's next notice. `Pending` has arranged a wakeup.
    fn look(&mut self, this: &Session, cx: &mut Context<'_>) -> Poll<Result<Notice, Failure>> {
        loop {
            let opened = self.admitted(this)?;
            if opened.suspended {
                let left = Failure::Refused("the session is suspended".into());
                return Poll::Ready(Err(left));
            }
            let id = opened.id.clone();
            if let Some(n) = self.next_notice(&id)? {
                return Poll::Ready(Ok(n));
            }
            let wakes = match self.endpoint.poll_wait(&id, cx) {
                Poll::Pending => true,
                Poll::Ready(Ok(None)) => false,
                Poll::Ready(Ok(Some(n))) => {
                    self.queue(n);
                    continue;
                },
                Poll::Ready(Err(e)) => {
                    return Poll::Ready(Err(crossed(<E as ProjectionNoticeSource>::failure(&e))));
                },
            };
            if !(wakes && self.gate.wake_on_lapse(&id, cx.waker())) {
                self.polls += 1;
                super::timer::wake_after(self.notice_poll, cx.waker().clone());
            }
            return Poll::Pending;
        }
    }

    fn next_notice(&mut self, id: &ProjectionSession) -> Result<Option<Notice>, Failure> {
        self.collect_notices(id)?;
        Ok(self
            .sessions
            .values_mut()
            .find(|o| &o.id == id)
            .and_then(|o| o.notices.pop_front()))
    }
}

impl<E, G> Handler for WitServer<E, G>
where
    E: ProjectionCatalog
        + ProjectionSource
        + PresentationSource
        + IntentSink
        + ResumableProjectionSource
        + ProjectionNoticeSource,
    <E as ProjectionSource>::Error: Display,
    <E as PresentationSource>::Error: Display,
    <E as IntentSink>::Error: Display,
    <E as ResumableProjectionSource>::Error: Display,
    <E as ProjectionNoticeSource>::Error: Display,
    G: SessionGate,
{
    fn mounts(&mut self) -> Result<Vec<String>, Failure> {
        capped(self.endpoint.mounts())
    }

    fn discover(&mut self, mount: Option<String>) -> Result<w::EndpointDescriptor, Failure> {
        let offered = match capped(mount)? {
            None => self.endpoint.describe(),
            Some(mount) => self
                .endpoint
                .describe_mount(&mount)
                .ok_or_else(|| Failure::Refused(format!("nothing is mounted at {mount}")))?,
        };
        capped(convert(offered)?)
    }

    fn open(
        &mut self,
        mount: Option<String>,
        request: w::SessionOpen,
    ) -> Result<(Session, w::SessionOpened), Failure> {
        let open = convert(capped(request)?)?;
        let (id, opened) = match capped(mount)? {
            None => self.gate.open(open)?,
            Some(mount) => self.gate.open_mount(&mount, open)?,
        };
        let reply = match convert(opened).and_then(capped) {
            Ok(reply) => reply,
            Err(failure) => {
                self.gate.closed(&id);
                return Err(failure);
            },
        };
        let handle = self.next;
        self.next += 1;
        self.sessions.insert(
            handle,
            Opened {
                id,
                notices: VecDeque::new(),
                suspended: false,
            },
        );
        Ok((Session(handle.to_le_bytes().to_vec()), reply))
    }

    fn session_snapshot(
        &mut self,
        this: &Session,
        ask: w::ProjectionAsk,
    ) -> Result<w::Envelope, Failure> {
        let session = self.admit(this)?;
        let ask = capped(ask)?;
        let snapshot = self
            .endpoint
            .snapshot(ProjectionRequest {
                version: convert(ask.version)?,
                session,
                score: convert(ask.score)?,
            })
            .map_err(|e| crossed(<E as ProjectionSource>::failure(&e)))?;
        capped(sealed(&snapshot)?)
    }

    fn session_fetch(
        &mut self,
        this: &Session,
        address: w::ContentHash,
    ) -> Result<w::ResourceBytes, Failure> {
        let session = self.admit(this)?;
        let found = self
            .endpoint
            .resource(ResourceRequest {
                session: session.clone(),
                resource: convert(address)?,
            })
            .map_err(|e| crossed(<E as PresentationSource>::failure(&e)))?;
        for_session(&session, &found.session)?;
        capped(w::ResourceBytes {
            address: convert(found.resource)?,
            bytes: found.bytes,
        })
    }

    fn session_chunk(
        &mut self,
        this: &Session,
        address: w::ContentHash,
        offset: u64,
        length: u32,
    ) -> Result<w::ResourceChunk, Failure> {
        let session = self.admit(this)?;
        let found = self
            .endpoint
            .resource_chunk(ResourceChunkRequest {
                session: session.clone(),
                resource: convert(address)?,
                offset,
                length,
            })
            .map_err(|e| crossed(<E as PresentationSource>::failure(&e)))?;
        for_session(&session, &found.session)?;
        let bytes = found
            .decode()
            .ok_or_else(|| Failure::Malformed("the chunk does not match its address".into()))?;
        capped(w::ResourceChunk {
            address: convert(found.resource)?,
            offset: found.offset,
            total_len: found.total_len,
            chunk: convert(found.chunk)?,
            bytes,
        })
    }

    fn session_resume(
        &mut self,
        this: &Session,
        ask: w::ResumeAsk,
    ) -> Result<w::ResumeReply, Failure> {
        let session = self.admit(this)?;
        let ask = capped(ask)?;
        let reply = self
            .endpoint
            .resume(ResumeRequest {
                session: session.clone(),
                epoch: SceneEpoch(ask.epoch),
                revision: Revision(ask.revision),
                engine_revision: convert(ask.engine_revision)?,
            })
            .map_err(|e| crossed(<E as ResumableProjectionSource>::failure(&e)))?;
        capped(match reply {
            ResumeReply::Current(at) => {
                for_session(&session, &at.session)?;
                w::ResumeReply::Current(Notice {
                    epoch: at.epoch.0,
                    revision: at.revision.0,
                })
            },
            ResumeReply::Diffs(diffs) => {
                w::ResumeReply::Diffs(diffs.iter().map(sealed).collect::<Result<_, _>>()?)
            },
            ResumeReply::Snapshot(snapshot) => w::ResumeReply::Keyframe(sealed(&*snapshot)?),
        })
    }

    fn session_intent(
        &mut self,
        this: &Session,
        call: w::IntentCall,
    ) -> Result<w::IntentResult, Failure> {
        let session = self.admit(this)?;
        let call = capped(call)?;
        let result = self
            .endpoint
            .invoke(IntentInvocation {
                session,
                target: InstanceId(call.target),
                observed_epoch: SceneEpoch(call.observed_epoch),
                observed_revision: Revision(call.observed_revision),
                intent: call.intent,
                payload: call.payload,
            })
            .map_err(|e| crossed(<E as IntentSink>::failure(&e)))?;
        capped(convert(result)?)
    }

    fn session_query(&mut self, this: &Session, ask: w::QueryAsk) -> Result<w::QueryPage, Failure> {
        let session = self.admit(this)?;
        let ask = capped(ask)?;
        let page = self
            .endpoint
            .query(QueryRequest {
                session: session.clone(),
                query: ask.query,
                offset: ask.offset,
                result: convert(ask.continues)?,
                max_bytes: ask.max_bytes,
            })
            .map_err(|e| crossed(<E as PresentationSource>::failure(&e)))?
            .ok_or_else(|| Failure::Refused("this endpoint holds no dataset".into()))?;
        for_session(&session, &page.session)?;
        capped(w::QueryPage {
            variables: page.variables,
            rows: page.rows,
            offset: page.offset,
            total_rows: page.total_rows,
            answer: convert(page.result)?,
        })
    }

    fn session_retained_pages(
        &mut self,
        this: &Session,
        limits: w::RetainedLimits,
    ) -> Result<w::RetainedPages, Failure> {
        let session = self.admit(this)?;
        let found = self
            .endpoint
            .retained_pages(RetainedPagesRequest {
                session: session.clone(),
                limits: convert(limits)?,
            })
            .map_err(|e| crossed(<E as PresentationSource>::failure(&e)))?
            .ok_or_else(|| Failure::Refused("this endpoint retains no page text".into()))?;
        for_session(&session, &found.session)?;
        capped(w::RetainedPages {
            applied: convert(found.applied)?,
            keeping: convert(found.keeping)?,
            pages: convert(found.pages)?,
            links: convert(found.links)?,
            unretained: convert(found.unretained)?,
            truncated: convert(found.truncated)?,
        })
    }

    fn session_suspend(&mut self, this: &Session) -> Result<(), Failure> {
        self.admitted(this)?.suspended = true;
        self.wake_waits();
        Ok(())
    }

    fn session_take_notice(&mut self, this: &Session) -> Result<Option<Notice>, Failure> {
        let id = self.admit(this)?;
        self.next_notice(&id)
    }

    fn session_wait_notice(
        &mut self,
        cx: &mut Context<'_>,
        this: &Session,
    ) -> Poll<Result<Notice, Failure>> {
        let found = self.look(this, cx);
        if found.is_ready() {
            // The endpoint and the gate may know only the latest wait, this one: the others
            // register again.
            self.wake_waits();
            let opened = handle_of(this).and_then(|handle| self.sessions.get(&handle));
            if let Some(opened) = opened {
                self.endpoint.end_wait(&opened.id);
            }
        } else if !self.waiting.iter().any(|w| w.will_wake(cx.waker())) {
            self.waiting.push(cx.waker().clone());
        }
        found
    }

    fn drop_session(&mut self, this: Session) {
        if let Some(opened) = handle_of(&this).and_then(|h| self.sessions.remove(&h)) {
            self.gate.closed(&opened.id);
            self.wake_waits();
        }
    }
}
