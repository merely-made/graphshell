use std::task::{Context, Poll, ready};

use chirograph::envelope::{self, Enveloped};
use chirograph::{
    Carrier, CarrierError, CarrierNotice, CarrierRequestBody, CarrierResponseBody, ProjectionAck,
    ProjectionDiff, ProjectionSession, ProjectionSnapshot, QueryResponse, ResourceChunkResponse,
    ResourceResponse, ResumeReply, RetainedPagesResponse, Revision, SceneEpoch, SessionOpened,
    SessionStatus,
};

use super::{Failure, Notice, capped, convert};
use crate::values::projections as w;

impl From<Failure> for CarrierError {
    fn from(f: Failure) -> Self {
        match f {
            Failure::Revoked => CarrierError::Lapsed(SessionStatus::Revoked),
            Failure::Expired => CarrierError::Lapsed(SessionStatus::Expired),
            Failure::Malformed(m) => CarrierError::Refused(format!("malformed value: {m}")),
            Failure::TooLarge(length) => {
                CarrierError::Refused(format!("value too large ({length} bytes)"))
            },
            Failure::Refused(message) => CarrierError::Refused(message),
            Failure::Disconnected(message) => CarrierError::Disconnected(message),
        }
    }
}

pub trait SessionCalls {
    type Session;
    fn mounts(&mut self) -> Result<Vec<String>, Failure>;
    fn discover(&mut self, mount: Option<&str>) -> Result<w::EndpointDescriptor, Failure>;
    fn open(
        &mut self,
        mount: Option<&str>,
        request: w::SessionOpen,
    ) -> Result<(Self::Session, w::SessionOpened), Failure>;
    fn snapshot(
        &mut self,
        s: &Self::Session,
        ask: w::ProjectionAsk,
    ) -> Result<w::Envelope, Failure>;
    fn fetch(
        &mut self,
        s: &Self::Session,
        address: w::ContentHash,
    ) -> Result<w::ResourceBytes, Failure>;
    fn chunk(
        &mut self,
        s: &Self::Session,
        address: w::ContentHash,
        offset: u64,
        length: u32,
    ) -> Result<w::ResourceChunk, Failure>;
    fn resume(&mut self, s: &Self::Session, ask: w::ResumeAsk) -> Result<w::ResumeReply, Failure>;
    fn intent(
        &mut self,
        s: &Self::Session,
        call: w::IntentCall,
    ) -> Result<w::IntentResult, Failure>;
    fn query(&mut self, s: &Self::Session, ask: w::QueryAsk) -> Result<w::QueryPage, Failure>;
    fn retained_pages(
        &mut self,
        s: &Self::Session,
        limits: w::RetainedLimits,
    ) -> Result<w::RetainedPages, Failure>;
    fn suspend(&mut self, s: &Self::Session) -> Result<(), Failure>;
    fn take_notice(&mut self, s: &Self::Session) -> Result<Option<Notice>, Failure>;
    fn wait_notice(&mut self, s: &Self::Session) -> Result<Notice, Failure>;
    fn poll_wait(
        &mut self,
        _s: &Self::Session,
        _cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Notice, Failure>>> {
        Poll::Ready(None)
    }
    fn end_wait(&mut self, _s: &Self::Session) {}
    fn close(&mut self, s: Self::Session) -> Result<(), Failure>;
}

pub struct WitCarrier<C: SessionCalls> {
    calls: C,
    mount: Option<String>,
    session: Option<C::Session>,
    id: Option<ProjectionSession>,
    version: Option<chirograph::ProtocolVersion>,
    lapsed: Option<SessionStatus>,
}

impl<C: SessionCalls> WitCarrier<C> {
    pub fn new(calls: C) -> Self {
        Self::to_mount(calls, None)
    }

    pub fn to_mount(calls: C, mount: Option<String>) -> Self {
        Self {
            calls,
            mount,
            session: None,
            id: None,
            version: None,
            lapsed: None,
        }
    }

    fn call<R>(
        &mut self,
        f: impl FnOnce(&mut C, &C::Session) -> Result<R, Failure>,
    ) -> Result<R, CarrierError> {
        let session = self
            .session
            .as_ref()
            .ok_or_else(|| CarrierError::Refused("no session is open".into()))?;
        Ok(f(&mut self.calls, session)?)
    }

    fn same(&mut self, session: &ProjectionSession) -> Result<(), CarrierError> {
        match &self.id {
            Some(id) if id != session => Err(CarrierError::Refused(format!(
                "session {} is not this carrier's {}",
                session.0, id.0
            ))),
            Some(_) => Ok(()),
            None => {
                self.id = Some(session.clone());
                Ok(())
            },
        }
    }

    fn notice(&self, n: Notice) -> Result<CarrierNotice, CarrierError> {
        let session = self
            .id
            .clone()
            .ok_or_else(|| CarrierError::Refused("notice before any session id".into()))?;
        Ok(CarrierNotice {
            session,
            epoch: SceneEpoch(n.epoch),
            revision: Revision(n.revision),
        })
    }
}

fn unsealed<P: Enveloped>(sealed: &w::Envelope) -> Result<P, Failure> {
    envelope::open(sealed).map_err(|e| Failure::Malformed(e.to_string()))
}

impl<C: SessionCalls> Carrier for WitCarrier<C> {
    fn request(&mut self, body: CarrierRequestBody) -> Result<CarrierResponseBody, CarrierError> {
        if let Some(status) = self.lapsed.take() {
            return Err(CarrierError::Lapsed(status));
        }
        use CarrierRequestBody as Q;
        use CarrierResponseBody as A;
        Ok(match body {
            Q::Discover => {
                let offered = self.calls.discover(self.mount.as_deref())?;
                A::Descriptor(convert(capped(offered)?)?)
            },
            Q::Open(open) => {
                if self.session.is_some() {
                    return Err(CarrierError::Refused("a session is already open".into()));
                }
                let requested = open.version;
                let (session, opened) = {
                    let open = capped(convert(*open)?)?;
                    self.calls.open(self.mount.as_deref(), open)?
                };
                let result: Result<SessionOpened, Failure> = capped(opened).and_then(convert);
                let opened = match result.and_then(|o| {
                    o.check_version(requested).map_err(Failure::Malformed)?;
                    Ok(o)
                }) {
                    Ok(o) => o,
                    Err(e) => {
                        let _ = self.calls.close(session);
                        return Err(e.into());
                    },
                };
                self.session = Some(session);
                self.version = Some(opened.version);
                self.id = opened
                    .descriptor
                    .projections
                    .first()
                    .map(|o| o.request.session.clone());
                A::Opened(Box::new(opened))
            },
            Q::Snapshot(request) => {
                self.same(&request.session)?;
                if self.version != Some(request.version) {
                    return Err(CarrierError::Refused("unagreed projection version".into()));
                }
                let ask = capped(w::ProjectionAsk {
                    version: convert(request.version)?,
                    score: convert(request.score)?,
                })?;
                let sealed = capped(self.call(|c, s| c.snapshot(s, ask))?)?;
                let snapshot: ProjectionSnapshot = unsealed(&sealed)?;
                self.same(&snapshot.session)?;
                if self.version != Some(snapshot.version) {
                    return Err(CarrierError::Refused("reply outside agreement".into()));
                }
                A::Snapshot(Box::new(snapshot))
            },
            Q::Resource(request) => {
                self.same(&request.session)?;
                let address = convert(request.resource)?;
                let found = capped(self.call(|c, s| c.fetch(s, address))?)?;
                A::Resource(ResourceResponse {
                    session: request.session,
                    resource: convert(found.address)?,
                    bytes: found.bytes,
                })
            },
            Q::ResourceChunk(request) => {
                self.same(&request.session)?;
                let address = convert(request.resource)?;
                let (offset, length) = (request.offset, request.length);
                let found = capped(self.call(|c, s| c.chunk(s, address, offset, length))?)?;
                A::ResourceChunk(Box::new(ResourceChunkResponse::carrying(
                    request.session,
                    convert(found.address)?,
                    found.offset,
                    found.total_len,
                    convert(found.chunk)?,
                    &found.bytes,
                )))
            },
            Q::Resume(request) => {
                self.same(&request.session)?;
                let ask = capped(w::ResumeAsk {
                    epoch: request.epoch.0,
                    revision: request.revision.0,
                    engine_revision: convert(request.engine_revision)?,
                })?;
                let reply = capped(self.call(|c, s| c.resume(s, ask))?)?;
                A::Resume(match reply {
                    w::ResumeReply::Current(at) => ResumeReply::Current(ProjectionAck {
                        session: request.session,
                        epoch: SceneEpoch(at.epoch),
                        revision: Revision(at.revision),
                    }),
                    w::ResumeReply::Diffs(sealed) => {
                        let mut diffs = Vec::with_capacity(sealed.len());
                        for sealed in &sealed {
                            let diff: ProjectionDiff = unsealed(sealed)?;
                            self.same(&diff.session)?;
                            if self.version != Some(diff.version) {
                                return Err(CarrierError::Refused(
                                    "reply outside agreement".into(),
                                ));
                            }
                            diffs.push(diff);
                        }
                        ResumeReply::Diffs(diffs)
                    },
                    w::ResumeReply::Keyframe(sealed) => {
                        let snapshot: ProjectionSnapshot = unsealed(&sealed)?;
                        self.same(&snapshot.session)?;
                        if self.version != Some(snapshot.version) {
                            return Err(CarrierError::Refused("reply outside agreement".into()));
                        }
                        ResumeReply::Snapshot(Box::new(snapshot))
                    },
                })
            },
            Q::Intent(intent) => {
                self.same(&intent.session)?;
                let call = capped(w::IntentCall {
                    target: intent.target.0,
                    observed_epoch: intent.observed_epoch.0,
                    observed_revision: intent.observed_revision.0,
                    intent: intent.intent,
                    payload: intent.payload,
                })?;
                A::Intent(convert(capped(self.call(|c, s| c.intent(s, call))?)?)?)
            },
            Q::Suspend => {
                self.call(|c, s| c.suspend(s))?;
                A::Suspended
            },
            Q::RetainedPages(request) => {
                self.same(&request.session)?;
                let limits = convert(request.limits)?;
                let pages = capped(self.call(|c, s| c.retained_pages(s, limits))?)?;
                A::RetainedPages(Box::new(RetainedPagesResponse {
                    session: request.session,
                    applied: convert(pages.applied)?,
                    keeping: convert(pages.keeping)?,
                    pages: convert(pages.pages)?,
                    links: convert(pages.links)?,
                    unretained: convert(pages.unretained)?,
                    truncated: convert(pages.truncated)?,
                }))
            },
            Q::Query(request) => {
                if request.fragment_byte().unwrap_or(0) != 0 {
                    return Err(CarrierError::Refused(
                        "the WIT v2 port cannot continue a query fragment".into(),
                    ));
                }
                self.same(&request.session)?;
                let ask = capped(w::QueryAsk {
                    terms_version: 2,
                    query: request.query,
                    offset: request.offset,
                    continues: convert(request.result)?,
                    max_bytes: request.max_bytes,
                })?;
                let page = capped(self.call(|c, s| c.query(s, ask))?)?;
                if page.terms_version != 2 {
                    return Err(CarrierError::Refused(
                        "expected N-Triples query cells (v2)".into(),
                    ));
                }
                A::Query(Box::new(QueryResponse {
                    session: request.session,
                    variables: page.variables,
                    rows: page.rows,
                    offset: page.offset,
                    total_rows: page.total_rows,
                    result: convert(page.answer)?,
                }))
            },
            Q::Close => {
                let session = self
                    .session
                    .take()
                    .ok_or_else(|| CarrierError::Refused("no session is open".into()))?;
                self.calls.close(session)?;
                A::Closed
            },
        })
    }

    fn take_notice(&mut self) -> Option<CarrierNotice> {
        let session = self.session.as_ref()?;
        match self.calls.take_notice(session) {
            Ok(n) => self.notice(n?).ok(),
            Err(failure) => {
                self.lapsed = CarrierError::from(failure).lapse();
                None
            },
        }
    }

    fn wait_for_notice(&mut self) -> Result<CarrierNotice, CarrierError> {
        if let Some(status) = self.lapsed.take() {
            return Err(CarrierError::Lapsed(status));
        }
        let n = self.call(|c, s| c.wait_notice(s))?;
        self.notice(n)
    }

    fn poll_wait(
        &mut self,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<CarrierNotice, CarrierError>>> {
        if let Some(status) = self.lapsed.take() {
            return Poll::Ready(Some(Err(CarrierError::Lapsed(status))));
        }
        let Some(session) = &self.session else {
            let none = CarrierError::Refused("no session is open".into());
            return Poll::Ready(Some(Err(none)));
        };
        let answer = ready!(self.calls.poll_wait(session, cx));
        Poll::Ready(answer.map(|answer| self.notice(answer?)))
    }

    fn end_wait(&mut self) {
        if let Some(session) = &self.session {
            self.calls.end_wait(session);
        }
    }

    fn shutdown(&mut self) -> Result<(), CarrierError> {
        match self.session.take() {
            Some(session) => self.calls.close(session).map_err(Into::into),
            None => Ok(()),
        }
    }
}
