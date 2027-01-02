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

use super::bindings::{Handler, Session};
use super::{Failure, Notice, capped, convert};
use crate::values::projections as w;
use crate::{
    IntentSink, PresentationSource, ProjectionCatalog, ProjectionNoticeSource, ProjectionSource,
    ResumableProjectionSource,
};

pub trait SessionGate {
    fn open(&mut self, open: SessionOpen) -> Result<(ProjectionSession, SessionOpened), Failure>;
    fn open_mount(
        &mut self,
        mount: &str,
        _open: SessionOpen,
    ) -> Result<(ProjectionSession, SessionOpened), Failure> {
        Err(Failure::Refused(format!(
            "no session is admitted to {mount}"
        )))
    }
    fn recheck(&mut self, session: &ProjectionSession) -> Result<(), Failure>;
    fn wake_on_lapse(&mut self, _session: &ProjectionSession, _waker: &Waker) -> bool {
        false
    }
    fn closed(&mut self, _session: &ProjectionSession) {}
}

struct Opened {
    version: chirograph::ProtocolVersion,
    id: ProjectionSession,
    notices: VecDeque<Notice>,
    suspended: bool,
}

pub struct WitServer<E, G> {
    pub endpoint: E,
    pub gate: G,
    sessions: BTreeMap<u64, Opened>,
    next: u64,
    waiting: Vec<Waker>,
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

    pub fn open_sessions(&self) -> usize {
        self.sessions.len()
    }

    pub fn notice_polls(&self) -> u64 {
        self.polls
    }

    fn wake_waits(&mut self) {
        self.waiting.drain(..).for_each(Waker::wake);
    }
}

#[cfg(feature = "wrpc")]
/// Serve a single binding. Preserve pre-existing direct sessions if this
/// provider is reused, and release all of this binding's resources on EOF.
///
/// # Errors
/// Returns protocol, channel, or binding initialization errors.
pub fn serve<E, G>(
    server: WitServer<E, G>,
    channel: impl crate::channel::Serve,
) -> std::io::Result<WitServer<E, G>>
where
    WitServer<E, G>: Handler + Send + 'static,
    G: SessionGate,
{
    let first = server.next;
    let server = std::sync::Arc::new(std::sync::Mutex::new(server));
    let ended = super::client::serve(server.clone(), channel, first);
    let mut server = std::sync::Arc::into_inner(server)
        .ok_or_else(|| std::io::Error::other("unfinished projection call"))?
        .into_inner()
        .map_err(|_| std::io::Error::other("provider panicked"))?;
    let remaining: Vec<_> = server
        .sessions
        .range(first..)
        .map(|(&key, _)| key)
        .collect();
    for key in remaining {
        server
            .release(first, Session(key.to_le_bytes().to_vec()))
            .map_err(|_| std::io::Error::other("session cleanup failed"))?;
    }
    ended.map(|()| server)
}

#[cfg(feature = "wrpc")]
impl<E, G> WitServer<E, G>
where
    Self: Handler,
{
    // Keys are issued contiguously only after successful open. A missing key
    // in this binding's issued range proves an earlier completed release.
    pub(super) fn release(&mut self, first: u64, session: Session) -> Result<(), Failure> {
        let key = handle_of(&session)
            .filter(|id| (first..self.next).contains(id))
            .ok_or_else(|| Failure::Refused("invalid session".into()))?;
        if self.sessions.contains_key(&key) {
            self.drop_session(session);
            if self.sessions.contains_key(&key) {
                return Err(Failure::Refused("session not released".into()));
            }
        }
        Ok(())
    }
}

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

    fn admit(
        &mut self,
        s: &Session,
    ) -> Result<(ProjectionSession, chirograph::ProtocolVersion), Failure> {
        let opened = self.admitted(s)?;
        opened.suspended = false;
        Ok((opened.id.clone(), opened.version))
    }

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
        let open: SessionOpen = convert(capped(request)?)?;
        let requested = open.version;
        let (id, mut opened) = match capped(mount)? {
            None => self.gate.open(open)?,
            Some(mount) => self.gate.open_mount(&mount, open)?,
        };
        if let Err(error) = opened.negotiate(requested) {
            self.gate.closed(&id);
            return Err(Failure::Refused(error));
        }
        let version = opened.version;
        let reply = match convert(opened).and_then(capped) {
            Ok(reply) => reply,
            Err(failure) => {
                self.gate.closed(&id);
                return Err(failure);
            },
        };
        let handle = self.next;
        let Some(next) = handle.checked_add(1) else {
            self.gate.closed(&id);
            return Err(Failure::Refused("session handles exhausted".into()));
        };
        self.next = next;
        self.sessions.insert(
            handle,
            Opened {
                version,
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
        let (session, version) = self.admit(this)?;
        let ask = capped(ask)?;
        if convert(ask.version)? != version {
            return Err(Failure::Refused("unagreed projection version".into()));
        }
        let snapshot = self
            .endpoint
            .snapshot(ProjectionRequest {
                version,
                session: session.clone(),
                score: convert(ask.score)?,
            })
            .map_err(|e| crossed(<E as ProjectionSource>::failure(&e)))?;
        if version != snapshot.version || snapshot.session != session {
            return Err(Failure::Malformed("snapshot outside agreement".into()));
        }
        capped(sealed(&snapshot)?)
    }

    fn session_fetch(
        &mut self,
        this: &Session,
        address: w::ContentHash,
    ) -> Result<w::ResourceBytes, Failure> {
        let (session, _) = self.admit(this)?;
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
        let (session, _) = self.admit(this)?;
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
        let (session, version) = self.admit(this)?;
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
        if !reply.agrees(version, &session) {
            return Err(Failure::Malformed("resume outside agreement".into()));
        }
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
        let (session, _) = self.admit(this)?;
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
        let (session, _) = self.admit(this)?;
        let ask = capped(ask)?;
        if ask.terms_version != 2 {
            return Err(Failure::Refused(
                "expected N-Triples query cells (v2)".into(),
            ));
        }
        let page = self
            .endpoint
            .query(QueryRequest {
                session: session.clone(),
                query: ask.query,
                offset: ask.offset,
                result: convert(ask.continues)?,
                accept: None,
                max_bytes: ask.max_bytes,
            })
            .map_err(|e| crossed(<E as PresentationSource>::failure(&e)))?
            .ok_or_else(|| Failure::Refused("this endpoint holds no dataset".into()))?;
        for_session(&session, &page.session)?;
        capped(w::QueryPage {
            terms_version: 2,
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
        let (session, _) = self.admit(this)?;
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
        let (id, _) = self.admit(this)?;
        self.next_notice(&id)
    }

    fn session_wait_notice(
        &mut self,
        cx: &mut Context<'_>,
        this: &Session,
    ) -> Poll<Result<Notice, Failure>> {
        let found = self.look(this, cx);
        if found.is_ready() {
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
            self.endpoint.end_wait(&opened.id);
            self.gate.closed(&opened.id);
            self.wake_waits();
        }
    }
}
