use std::task::{Context, Poll, ready};

use chirograph::{
    Carrier, CarrierError, CarrierFailure, CarrierNotice, CarrierRequestBody, CarrierResponseBody,
    EndpointDescriptor, IntentInvocation, IntentResult, ProjectionRequest, ProjectionSession,
    ProjectionSnapshot, QueryRequest, QueryResponse, ResourceChunkRequest, ResourceChunkResponse,
    ResourceRequest, ResourceResponse, ResumeReply, ResumeRequest, RetainedPagesRequest,
    RetainedPagesResponse,
};

use super::{Connect, Relay, RelayError};
use crate::{
    IntentSink, PresentationSource, ProjectionCatalog, ProjectionNoticeSource, ProjectionSource,
    ResumableProjectionSource,
};

impl<K: Connect> ProjectionCatalog for Relay<K> {
    fn describe(&self) -> EndpointDescriptor {
        self.descriptor.clone()
    }

    fn mounts(&self) -> Vec<String> {
        self.mounts.keys().cloned().collect()
    }

    fn describe_mount(&self, mount: &str) -> Option<EndpointDescriptor> {
        self.mounts.get(mount).cloned()
    }
}

impl<K: Connect> ProjectionSource for Relay<K> {
    type Error = RelayError;

    fn failure(error: &RelayError) -> CarrierFailure {
        error.failure()
    }

    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, RelayError> {
        let outer = request.session.clone();
        match self.call(&outer, |session| {
            CarrierRequestBody::Snapshot(ProjectionRequest { session, ..request })
        })? {
            CarrierResponseBody::Snapshot(snapshot) => Ok(ProjectionSnapshot {
                session: outer,
                ..*snapshot
            }),
            other => Err(self.fault(&outer, "snapshot", &other)),
        }
    }
}

impl<K: Connect> PresentationSource for Relay<K> {
    type Error = RelayError;

    fn failure(error: &RelayError) -> CarrierFailure {
        error.failure()
    }

    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, RelayError> {
        let outer = request.session.clone();
        match self.call(&outer, |session| {
            CarrierRequestBody::Resource(ResourceRequest { session, ..request })
        })? {
            CarrierResponseBody::Resource(resource) => Ok(ResourceResponse {
                session: outer,
                ..resource
            }),
            other => Err(self.fault(&outer, "resource", &other)),
        }
    }

    fn resource_chunk(
        &mut self,
        request: ResourceChunkRequest,
    ) -> Result<ResourceChunkResponse, RelayError> {
        let outer = request.session.clone();
        match self.call(&outer, |session| {
            CarrierRequestBody::ResourceChunk(ResourceChunkRequest { session, ..request })
        })? {
            CarrierResponseBody::ResourceChunk(chunk) => Ok(ResourceChunkResponse {
                session: outer,
                ..*chunk
            }),
            other => Err(self.fault(&outer, "resource chunk", &other)),
        }
    }

    fn retained_pages(
        &mut self,
        request: RetainedPagesRequest,
    ) -> Result<Option<RetainedPagesResponse>, RelayError> {
        let outer = request.session.clone();
        match self.call(&outer, |session| {
            CarrierRequestBody::RetainedPages(RetainedPagesRequest { session, ..request })
        })? {
            CarrierResponseBody::RetainedPages(pages) => Ok(Some(RetainedPagesResponse {
                session: outer,
                ..*pages
            })),
            other => Err(self.fault(&outer, "retained pages", &other)),
        }
    }

    fn query_delivery(
        &mut self,
        request: QueryRequest,
    ) -> Result<Option<chirograph::QueryDelivery>, RelayError> {
        use chirograph::QueryDelivery;
        let outer = request.session.clone();
        match self.call(&outer, |session| {
            CarrierRequestBody::Query(QueryRequest { session, ..request })
        })? {
            CarrierResponseBody::Query(mut page) => {
                page.session = outer;
                Ok(Some(QueryDelivery::Page(*page)))
            },
            CarrierResponseBody::QueryV3(mut fragment) => {
                fragment.session = outer;
                Ok(Some(QueryDelivery::Fragment(*fragment)))
            },
            other => Err(self.fault(&outer, "query", &other)),
        }
    }
    fn query(&mut self, request: QueryRequest) -> Result<Option<QueryResponse>, RelayError> {
        let outer = request.session.clone();
        match self.call(&outer, |session| {
            CarrierRequestBody::Query(QueryRequest { session, ..request })
        })? {
            CarrierResponseBody::Query(page) => Ok(Some(QueryResponse {
                session: outer,
                ..*page
            })),
            other => Err(self.fault(&outer, "query", &other)),
        }
    }
}

impl<K: Connect> ResumableProjectionSource for Relay<K> {
    type Error = RelayError;

    fn failure(error: &RelayError) -> CarrierFailure {
        error.failure()
    }

    fn resume(&mut self, request: ResumeRequest) -> Result<ResumeReply, RelayError> {
        let outer = request.session.clone();
        let reply = match self.call(&outer, |session| {
            CarrierRequestBody::Resume(ResumeRequest { session, ..request })
        })? {
            CarrierResponseBody::Resume(reply) => reply,
            other => return Err(self.fault(&outer, "resume", &other)),
        };
        Ok(match reply {
            ResumeReply::Current(mut ack) => {
                ack.session = outer;
                ResumeReply::Current(ack)
            },
            ResumeReply::Diffs(mut diffs) => {
                for diff in &mut diffs {
                    diff.session = outer.clone();
                }
                ResumeReply::Diffs(diffs)
            },
            ResumeReply::Snapshot(mut snapshot) => {
                snapshot.session = outer;
                ResumeReply::Snapshot(snapshot)
            },
        })
    }
}

impl<K: Connect> IntentSink for Relay<K> {
    type Error = RelayError;

    fn failure(error: &RelayError) -> CarrierFailure {
        error.failure()
    }

    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, RelayError> {
        let outer = intent.session.clone();
        match self.call(&outer, |session| {
            CarrierRequestBody::Intent(IntentInvocation { session, ..intent })
        })? {
            CarrierResponseBody::Intent(result) => Ok(result),
            other => Err(self.fault(&outer, "intent", &other)),
        }
    }
}

impl<K: Connect> ProjectionNoticeSource for Relay<K> {
    type Error = RelayError;

    fn failure(error: &RelayError) -> CarrierFailure {
        error.failure()
    }

    fn poll_wait(
        &mut self,
        session: &ProjectionSession,
        cx: &mut Context<'_>,
    ) -> Poll<Result<Option<CarrierNotice>, RelayError>> {
        let leg = self
            .legs
            .get_mut(session)
            .ok_or_else(|| RelayError::unheld(session))?;
        if let Some(ended) = &leg.ended {
            return Poll::Ready(Err(ended.clone().into()));
        }
        Poll::Ready(match ready!(leg.carrier.poll_wait(cx)) {
            None => Ok(None),
            Some(Ok(notice)) => Ok(Some(CarrierNotice {
                session: session.clone(),
                ..notice
            })),
            Some(Err(error)) => {
                if !matches!(error, CarrierError::Refused(_)) {
                    leg.ended = Some(error.clone());
                }
                Err(error.into())
            },
        })
    }

    fn end_wait(&mut self, session: &ProjectionSession) {
        if let Some(leg) = self.legs.get_mut(session) {
            leg.carrier.end_wait();
        }
    }

    fn poll_notice_for(
        &mut self,
        session: &ProjectionSession,
    ) -> Result<Option<CarrierNotice>, RelayError> {
        let leg = self.legs.get_mut(session).filter(|leg| leg.ended.is_none());
        Ok(leg
            .and_then(|leg| leg.carrier.take_notice())
            .map(|notice| CarrierNotice {
                session: session.clone(),
                ..notice
            }))
    }

    fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, RelayError> {
        for (outer, leg) in &mut self.legs {
            if leg.ended.is_some() {
                continue;
            }
            if let Some(notice) = leg.carrier.take_notice() {
                return Ok(Some(CarrierNotice {
                    session: outer.clone(),
                    ..notice
                }));
            }
        }
        Ok(None)
    }
}
