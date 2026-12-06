// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! The owner window's route to one of its meres: the sessions and the attached
//! session's graph, under the owner's own principal, read-only. It is served
//! to the resident's desktop child over its inherited pipe and is never
//! registered on the application door. Custody is checked before and after
//! every read.

use super::causal_endpoint::CausalEndpoint;
use super::*;
use chirograph::{CarrierFailure, CarrierOutput, CarrierRequest, CarrierResponse};
use mere_overmap::owner_window::OWNER_APPLICATION;

const READ_ONLY: &str = "The owner window only reads this mere.";

enum Reader {
    Local(Box<MereEndpoint>),
    Replica(Box<CausalEndpoint>),
}

enum Gate {
    Local(Arc<MereShared>),
    Replica(Arc<crate::sync::domain_graph::GraphReplica<Protected<RedbBackend>>>),
}

impl Gate {
    fn check(&self) -> Result<(), String> {
        match self {
            Self::Local(shared) => shared.custody.writable(),
            Self::Replica(replica) => replica.check_access(),
        }
    }
}

/// A read-only route over one mere for the owner window.
pub struct OwnerRoute {
    reader: Reader,
    gate: Gate,
    attached: SessionId,
}

fn disclosed(session: &ProjectionSession) -> Result<(), String> {
    match session.0.as_str() {
        MERE_SESSIONS | MERE_GRAPH => Ok(()),
        other => Err(format!("The owner window reads no projection {other:?}.")),
    }
}

macro_rules! read {
    ($self:ident, $endpoint:ident => $call:expr) => {{
        $self.gate.check()?;
        let out = match &mut $self.reader {
            Reader::Local($endpoint) => $call,
            Reader::Replica($endpoint) => $call,
        }?;
        $self.gate.check()?;
        Ok::<_, String>(out)
    }};
}

impl OwnerRoute {
    /// The session the graph projection shows.
    pub fn attached(&self) -> SessionId {
        self.attached
    }

    /// The encoded descriptor a client builds its route session from.
    pub fn descriptor(&self) -> Result<Vec<u8>, String> {
        chirograph::wire::encode(&self.describe()).map_err(|e| e.to_string())
    }

    /// Answer one encoded carrier request.
    pub fn answer(&mut self, item: &[u8]) -> Result<Vec<u8>, String> {
        let request: CarrierRequest = chirograph::wire::decode(item).map_err(|e| e.to_string())?;
        let response = graphshell_endpoint::dispatch_common(self, request, &mut |route, request| {
            route.resume(request)
        })
        .unwrap_or_else(|plane| CarrierResponse {
            id: plane.id,
            body: Err(CarrierFailure {
                message: "The owner window's pipe has no session plane.".into(),
            }),
        });
        chirograph::wire::encode(&CarrierOutput::Response(response)).map_err(|e| e.to_string())
    }

    /// Every pending notice, encoded.
    pub fn notices(&mut self) -> Result<Vec<Vec<u8>>, String> {
        let mut items = Vec::new();
        while let Some(notice) = self.poll_notice()? {
            items.push(
                chirograph::wire::encode(&CarrierOutput::Notice(notice))
                    .map_err(|e| e.to_string())?,
            );
        }
        Ok(items)
    }
}

impl ProjectionCatalog for OwnerRoute {
    fn describe(&self) -> EndpointDescriptor {
        let mut descriptor = match &self.reader {
            Reader::Local(endpoint) => endpoint.describe(),
            Reader::Replica(endpoint) => endpoint.describe(),
        };
        if self.gate.check().is_err() {
            descriptor.projections.clear();
        }
        descriptor
            .projections
            .retain(|offer| disclosed(&offer.request.session).is_ok());
        descriptor
    }
}

impl ProjectionSource for OwnerRoute {
    type Error = String;
    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, String> {
        disclosed(&request.session)?;
        read!(self, endpoint => endpoint.snapshot(request))
    }
}

impl PresentationSource for OwnerRoute {
    type Error = String;
    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, String> {
        disclosed(&request.session)?;
        read!(self, endpoint => endpoint.resource(request))
    }

    fn retained_pages(
        &mut self,
        _request: chirograph::RetainedPagesRequest,
    ) -> Result<Option<chirograph::RetainedPagesResponse>, String> {
        Ok(None)
    }
}

impl IntentSink for OwnerRoute {
    type Error = String;
    fn invoke(&mut self, _intent: IntentInvocation) -> Result<IntentResult, String> {
        self.gate.check()?;
        Ok(IntentResult::Rejected {
            reason: READ_ONLY.into(),
        })
    }
}

impl ProjectionNoticeSource for OwnerRoute {
    type Error = String;
    fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, String> {
        loop {
            let notice: Option<CarrierNotice> = read!(self, endpoint => endpoint.poll_notice())?;
            match notice {
                Some(notice) if disclosed(&notice.session).is_err() => continue,
                other => return Ok(other),
            }
        }
    }
}

impl ResumableProjectionSource for OwnerRoute {
    type Error = String;
    fn resume(&mut self, request: ResumeRequest) -> Result<ResumeReply, String> {
        let projection = self
            .describe()
            .projections
            .into_iter()
            .find(|offer| offer.request.session == request.session)
            .ok_or("resume names a projection the owner window does not read")?
            .request;
        Ok(chirograph::keyframe_reply(
            &request,
            self.snapshot(projection)?,
        ))
    }
}

impl MereRoutes {
    /// Open the owner window's read-only route over `mere`, attached to
    /// `selection` or its latest live session. Never mints a session, attaches
    /// an application or publishes a grant.
    pub async fn owner_route(
        &self,
        mere: &MereRecord,
        selection: Option<SessionId>,
    ) -> Result<OwnerRoute, String> {
        if mere.persona != self.persona() || mere.id != MereId::derive(mere.persona, &mere.domain) {
            return Err("The selected mere has changed.".into());
        }
        let domain = mere.domain.as_str();
        let shared = self.inner.served.lock().await.get(domain).cloned();
        if let Some(shared) = shared {
            if shared.mere != mere.id || shared.persona != mere.persona {
                return Err("The selected mere has changed.".into());
            }
            shared.custody.writable()?;
            let mut live = shared.sessions().list().await.map_err(|e| e.to_string())?;
            live.retain(|m| m.trashed.is_none());
            live.sort_by_key(|m| (std::cmp::Reverse(m.updated_at), m.session_id));
            let attached = match selection {
                Some(id) if live.iter().any(|m| m.session_id == id) => id,
                Some(_) => return Err("This saved session is no longer available.".into()),
                None => {
                    live.first()
                        .ok_or("This mere has no saved sessions.")?
                        .session_id
                },
            };
            let endpoint = MereEndpoint::owner(Arc::clone(&shared), attached).await?;
            shared.custody.writable()?;
            return Ok(OwnerRoute {
                reader: Reader::Local(Box::new(endpoint)),
                gate: Gate::Local(shared),
                attached,
            });
        }
        let replica = self
            .inner
            .causal_served
            .lock()
            .await
            .get(domain)
            .cloned()
            .ok_or("This mere is unavailable.")?;
        replica.check_access()?;
        let (graph, record, blobs) = (Arc::clone(&replica), mere.clone(), self.inner.domain_blobs.clone());
        let endpoint =
            tokio::task::block_in_place(|| CausalEndpoint::owner(graph, record, blobs, selection))?;
        let attached = endpoint.attached().ok_or("This mere has no saved sessions.")?;
        replica.check_access()?;
        Ok(OwnerRoute {
            reader: Reader::Replica(Box::new(endpoint)),
            gate: Gate::Replica(replica),
            attached,
        })
    }
}

impl MereEndpoint {
    /// The owner window's endpoint on `attached`, read as
    /// [`OWNER_APPLICATION`]; no view handoff.
    async fn owner(shared: Arc<MereShared>, attached: SessionId) -> Result<Self, String> {
        let host = shared.host(attached).await?;
        let seen_graph = {
            let host = host.lock().await;
            (host.projection_epoch(), host.projection_revision())
        };
        Ok(Self {
            seen_sessions: shared.lifecycle.load(Ordering::SeqCst),
            seen_archive: shared.lifecycle.load(Ordering::SeqCst),
            shared,
            app: OWNER_APPLICATION.into(),
            attached,
            host,
            handoff: false,
            handoff_checked: None,
            history: history::GraphHistory::default(),
            seen_graph,
            seen_notes: seen_graph,
            notes_query: String::new(),
            notes_searches: 0,
        })
    }
}
