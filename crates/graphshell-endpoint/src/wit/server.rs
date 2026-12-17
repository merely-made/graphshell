// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Serving a complete endpoint through the generated handler.

use std::collections::{BTreeMap, VecDeque};
use std::fmt::Display;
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
    /// Recheck the session's authority before a call discloses anything
    /// (D13): a lapse is `revoked` or `expired`.
    fn recheck(&mut self, session: &ProjectionSession) -> Result<(), Failure>;
    /// The session closed: dropped, or its channel ended.
    fn closed(&mut self, _session: &ProjectionSession) {}
}

struct Opened {
    id: ProjectionSession,
    notices: VecDeque<Notice>,
}

/// An endpoint and its gate behind the generated handler. Handles are
/// minted per server, so a handle from another channel names nothing here.
pub struct WitServer<E, G> {
    pub endpoint: E,
    pub gate: G,
    sessions: BTreeMap<u64, Opened>,
    next: u64,
    polls: u64,
}

/// How often [`Handler::session_wait_notice`] polls an endpoint that offers
/// no blocking wait of its own.
const NOTICE_POLL: Duration = Duration::from_millis(5);

impl<E, G> WitServer<E, G> {
    pub fn new(endpoint: E, gate: G) -> Self {
        Self {
            endpoint,
            gate,
            sessions: BTreeMap::new(),
            next: 1,
            polls: 0,
        }
    }

    /// The sessions still open.
    pub fn open_sessions(&self) -> usize {
        self.sessions.len()
    }

    /// How many times a notice wait has slept for want of a blocking wait.
    pub fn notice_polls(&self) -> u64 {
        self.polls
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
    fn admit(&mut self, s: &Session) -> Result<ProjectionSession, Failure> {
        let handle = <[u8; 8]>::try_from(s.0.as_slice())
            .map(u64::from_le_bytes)
            .map_err(|_| Failure::Refused("malformed session handle".into()))?;
        let id = self
            .sessions
            .get(&handle)
            .map(|o| o.id.clone())
            .ok_or_else(|| Failure::Refused("no such session".into()))?;
        self.gate.recheck(&id)?;
        Ok(id)
    }

    /// Move the endpoint's notices into their sessions' queues.
    fn collect_notices(&mut self) -> Result<(), Failure> {
        while let Some(n) = self
            .endpoint
            .poll_notice()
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
        }
    }

    fn next_notice(&mut self, id: &ProjectionSession) -> Result<Option<Notice>, Failure> {
        self.collect_notices()?;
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
    fn discover(&mut self) -> Result<w::EndpointDescriptor, Failure> {
        capped(convert(self.endpoint.describe())?)
    }

    fn open(&mut self, request: w::SessionOpen) -> Result<(Session, w::SessionOpened), Failure> {
        let (id, opened) = self.gate.open(convert(capped(request)?)?)?;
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
        self.admit(this).map(|_| ())
    }

    fn session_take_notice(&mut self, this: &Session) -> Result<Option<Notice>, Failure> {
        let id = self.admit(this)?;
        self.next_notice(&id)
    }

    fn session_wait_notice(&mut self, this: &Session) -> Result<Notice, Failure> {
        loop {
            // Rechecked each round, so a revocation ends the wait. A
            // revocation that lands while the endpoint blocks shows when the
            // endpoint returns.
            let id = self.admit(this)?;
            if let Some(n) = self.next_notice(&id)? {
                return Ok(n);
            }
            match self
                .endpoint
                .wait_notice(&id)
                .map_err(|e| crossed(<E as ProjectionNoticeSource>::failure(&e)))?
            {
                Some(n) => self.queue(n),
                None => {
                    self.polls += 1;
                    std::thread::sleep(NOTICE_POLL);
                },
            }
        }
    }

    fn drop_session(&mut self, this: Session) {
        let handle = <[u8; 8]>::try_from(this.0.as_slice()).map(u64::from_le_bytes);
        if let Some(opened) = handle.ok().and_then(|h| self.sessions.remove(&h)) {
            self.gate.closed(&opened.id);
        }
    }
}
