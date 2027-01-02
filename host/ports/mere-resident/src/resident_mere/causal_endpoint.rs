mod cards;
mod carry;
mod history;
pub(super) mod media;
mod promotion;
mod serve;
use super::*;
use cards::card;
use history::{forks, live, shared};
pub(super) use carry::{Carried, Store};
pub(super) use history::lines;
use crate::sync::domain_graph::{DomainView, GraphRecord, GraphReplica};
use mere_overmap::wire::RESOLVE_HEADS_INTENT;
use mere_overmap::wire::graph_change::{
    FROM_LABEL, HELD, HOLD_INTENT, HOLD_SCHEMA, HeldHeads, HoldV1, SESSION_GRAPH_CHANGE_SCHEMA,
    SessionGraphChangeV1,
};
use pandect::domain_graph::{GraphLine, GraphLineEvent};
use session_item::domain_media::{MEDIA_INTENT, MERE_MEDIA};
use stickleback::domain::RevisionId;

type Replica = GraphReplica<Protected<RedbBackend>>;

pub(super) fn initial_session(mere: &MereRecord) -> GraphRecord {
    GraphRecord {
        line: SessionId(uuid::Uuid::new_v5(&mere.id.0, b"initial-session")),
        bases: Vec::new(),
        event: GraphLineEvent::Mint,
    }
}

pub(super) struct CausalEndpoint {
    home_access: Option<crate::resident_reservoir::homes::Access>,
    graph: Arc<Replica>,
    media: media::MediaSession,
    grants: Option<AppRouteGrants>,
    request: AppRequest,
    mere: MereRecord,
    attached: Option<SessionId>,
    seen: BTreeMap<String, (SceneEpoch, Revision)>,
    polled: Option<(u64, u64, u64, Option<SessionId>)>,
    disclosed: BTreeMap<SessionId, (SessionId, RevisionId)>,
    held: HeldHeads,
    resources: BTreeMap<String, BTreeMap<ContentHash, Vec<u8>>>,
}

impl CausalEndpoint {
    fn check(&self) -> Result<(), String> {
        if let Some(grants) = &self.grants {
            self.home_access
                .as_ref()
                .ok_or("missing home grant")?
                .check(self.request.app.as_str())?;
            grants
                .current()
                .permits(&self.request.app, &self.request.route)
                .map_err(|e| e.to_string())?;
        }
        self.graph.check_access()
    }

    pub(super) fn owner(
        graph: Arc<Replica>,
        mere: MereRecord,
        blobs: Option<crate::resident_blobs::ResidentBlobCustody>,
        selection: Option<SessionId>,
    ) -> Result<Self, String> {
        let mut endpoint = Self {
            graph,
            home_access: None,
            grants: None,
            request: AppRequest::new(
                AppId::new(mere_overmap::owner_window::OWNER_APPLICATION),
                AppRouteId::new(&mere_route_id(mere.domain.as_str())).map_err(|e| e.to_string())?,
            ),
            mere,
            media: media::MediaSession::new(blobs),
            polled: None,
            attached: None,
            seen: BTreeMap::new(),
            disclosed: BTreeMap::new(),
            held: HeldHeads::new(),
            resources: Default::default(),
        };
        let view = endpoint.view()?;
        let live: Vec<SessionId> = lines(&endpoint.mere, &view)
            .into_iter()
            .filter(|(_, (_, head))| !view.revisions[head].state.trashed)
            .map(|(id, _)| id)
            .collect();
        endpoint.attached = Some(match selection {
            Some(id) if live.contains(&id) => id,
            Some(_) => return Err("This saved session is no longer available.".into()),
            None => *live.first().ok_or("This mere has no saved sessions.")?,
        });
        Ok(endpoint)
    }

    pub(super) fn attached(&self) -> Option<SessionId> {
        self.attached
    }

    fn view(&self) -> Result<Arc<DomainView>, String> {
        self.check()?;
        run(self.graph.view())
    }

    fn selected(
        &self,
        view: &DomainView,
        current: &BTreeMap<SessionId, (SessionId, RevisionId)>,
    ) -> Result<(SessionId, SessionId, RevisionId), String> {
        let id = self
            .attached
            .filter(|id| current.contains_key(id))
            .or_else(|| {
                current.iter().find_map(|(id, (_, head))| {
                    (!view.revisions[head].state.trashed).then_some(*id)
                })
            })
            .or_else(|| current.keys().next().copied())
            .ok_or("this mere has no session")?;
        let (line, head) = current[&id];
        Ok((id, line, head))
    }

    fn position(&self, scope: &str, view: &DomainView) -> (SceneEpoch, Revision) {
        if scope == MERE_MEDIA {
            return (SESSIONS_EPOCH, Revision(self.media.revision));
        }
        let mut hash = blake3::Hasher::new();
        hash.update(self.mere.id.0.as_bytes());
        if scope == MERE_GRAPH {
            if let Ok((alias, _, _)) = self.selected(view, &lines(&self.mere, view)) {
                hash.update(alias.as_uuid().as_bytes());
            }
        }
        if scope == MERE_SESSIONS {
            if let Some(attached) = self.attached {
                hash.update(attached.as_uuid().as_bytes());
            }
        }
        let epoch = u64::from_le_bytes(hash.finalize().as_bytes()[..8].try_into().unwrap());
        (
            SceneEpoch(epoch),
            Revision((view.accepted.len() + view.pending.len() + view.rejected.len()) as u64),
        )
    }

    fn disclose(
        &self,
        session: SessionId,
        state: &GraphLine<kernel::graph::Graph>,
        read_only: bool,
        (epoch, revision): (SceneEpoch, Revision),
    ) -> Result<Vec<u8>, String> {
        serde_json::to_vec(&session_item::SessionGraphV1 {
            schema: session_item::SESSION_GRAPH_SCHEMA.into(),
            application: self.request.app.as_str().into(),
            views: Default::default(),
            attention: Default::default(),
            session,
            read_only,
            epoch,
            revision,
            graph: state.graph.to_snapshot_at(0),
            facets: state.graph.facets().clone(),
        })
        .map_err(|e| e.to_string())
    }

    /// The attached graph for a door that holds an earlier head of it.
    fn change(
        &self,
        session: SessionId,
        view: &DomainView,
        head: RevisionId,
        (epoch, revision): (SceneEpoch, Revision),
    ) -> Result<Option<SessionGraphChangeV1>, String> {
        let Some(from) = self.held.get(&session) else {
            return Ok(None);
        };
        let base = *blake3::Hash::from_hex(from)
            .map_err(|e| e.to_string())?
            .as_bytes();
        let edits = run(self.graph.edits_between(view, base, head))?;
        Ok(edits.map(|edits| SessionGraphChangeV1 {
            schema: SESSION_GRAPH_CHANGE_SCHEMA.into(),
            application: self.request.app.as_str().into(),
            session,
            read_only: view.revisions[&head].state.trashed,
            epoch,
            revision,
            from: from.clone(),
            edits,
        }))
    }

    fn invoke_checked(&mut self, intent: IntentInvocation) -> Result<IntentResult, String> {
        let view = self.view()?;
        let scope = intent.session.0.as_str();
        let current = lines(&self.mere, &view);
        let (epoch, revision) = self.position(scope, &view);
        if intent.observed_epoch != epoch || intent.observed_revision != revision {
            return Ok(IntentResult::stale(epoch, revision));
        }
        if scope == MERE_MEDIA && intent.target == InstanceId(0) && intent.intent == MEDIA_INTENT {
            self.media.invoke(&self.graph, &intent.payload)?;
            return Ok(IntentResult::Accepted);
        }
        if scope == MERE_GRAPH && intent.target == InstanceId(0) && intent.intent == HOLD_INTENT {
            let held: HoldV1 =
                chirograph::wire::decode(&intent.payload).map_err(|e| e.to_string())?;
            let named = |head: &String| blake3::Hash::from_hex(head).is_ok();
            if held.schema != HOLD_SCHEMA || held.heads.len() > HELD {
                return Err("unknown or too many held sessions".into());
            }
            if !held.heads.values().all(named) {
                return Err("a held head is not a revision".into());
            }
            self.held = held.heads;
            return Ok(IntentResult::Accepted);
        }
        let record = if scope == MERE_GRAPH
            && [session_item::APPLY_EDITS_INTENT, RESOLVE_HEADS_INTENT]
                .contains(&intent.intent.as_str())
            && intent.target == InstanceId(0)
        {
            let payload: ApplyEditsV1 =
                chirograph::wire::decode(&intent.payload).map_err(|e| e.to_string())?;
            let (alias, line, head) = self.selected(&view, &current)?;
            if self.disclosed.get(&alias) != Some(&(line, head))
                || payload.expected_revision.is_some_and(|r| r != revision)
            {
                return Ok(IntentResult::stale(epoch, revision));
            }
            if payload.schema != session_item::APPLY_EDITS_SCHEMA {
                return Err("unknown graph edit schema".into());
            }
            let author = Author::person(self.mere.persona.as_uuid().to_string())
                .via(self.request.app.as_str());
            let entries = payload
                .edits
                .into_iter()
                .map(|delta| kernel::graph::AttributedDelta {
                    author: author.clone(),
                    delta,
                })
                .collect();
            if intent.intent == RESOLVE_HEADS_INTENT {
                GraphRecord {
                    line,
                    bases: live(&view, &line),
                    event: GraphLineEvent::Resolve {
                        starting: head,
                        entries,
                    },
                }
            } else {
                GraphRecord {
                    line,
                    bases: vec![head],
                    event: GraphLineEvent::Edit { entries },
                }
            }
        } else if scope == MERE_SESSIONS {
            let action: SessionsActionV1 =
                chirograph::wire::decode(&intent.payload).map_err(|e| e.to_string())?;
            if action.schema != SESSIONS_SCHEMA {
                return Err("unknown session action schema".into());
            }
            if intent.intent == MINT_SESSION_INTENT
                && intent.target == InstanceId(0)
                && action.session.is_none()
            {
                GraphRecord {
                    line: SessionId::new(),
                    bases: Vec::new(),
                    event: GraphLineEvent::Mint,
                }
            } else {
                let id = action
                    .session
                    .ok_or("session action requires a session id")?;
                let target = intent
                    .target
                    .0
                    .checked_sub(1)
                    .and_then(|i| current.keys().nth(i as usize));
                if target != Some(&id) {
                    return Err("action target differs from its session".into());
                }
                let (line, head) = current[&id];
                match intent.intent.as_str() {
                    ATTACH_SESSION_INTENT => {
                        self.attached = Some(id);
                        self.disclosed.clear();
                        return Ok(IntentResult::Accepted);
                    },
                    FORK_SESSION_INTENT => GraphRecord {
                        line: SessionId::new(),
                        bases: vec![head],
                        event: GraphLineEvent::Fork,
                    },
                    TRASH_SESSION_INTENT => GraphRecord {
                        line,
                        bases: vec![head],
                        event: GraphLineEvent::Trash,
                    },
                    RESTORE_SESSION_INTENT => GraphRecord {
                        line,
                        bases: vec![head],
                        event: GraphLineEvent::Restore,
                    },
                    _ => return Err("unknown session action".into()),
                }
            }
        } else {
            return Err("action is unavailable for this target".into());
        };
        let line = record.line;
        run(self.graph.author(record))?;
        self.attached = Some(line);
        Ok(IntentResult::Accepted)
    }
}

impl ProjectionCatalog for CausalEndpoint {
    fn describe(&self) -> EndpointDescriptor {
        let projections = if self.check().is_ok() {
            [
                ("Sessions", MERE_SESSIONS),
                ("Attached session", MERE_GRAPH),
                ("Domain media", MERE_MEDIA),
            ]
            .into_iter()
            .map(|(label, name)| ProjectionOffer {
                label: label.into(),
                request: ProjectionRequest {
                    session: ProjectionSession(name.into()),
                    ..MereEndpoint::sessions_request()
                },
            })
            .collect()
        } else {
            Vec::new()
        };
        EndpointDescriptor {
            label: self.mere.domain.to_string(),
            projections,
        }
    }
}
impl ProjectionSource for CausalEndpoint {
    type Error = String;
    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, String> {
        crate::resident_projection::check_card_version(request.version)?;
        let view = self.view()?;
        let scope = request.session.0.as_str();
        let cards = self.cards(scope, &view)?;
        let (epoch, revision) = self.position(scope, &view);
        self.seen.insert(scope.into(), (epoch, revision));
        if scope == MERE_GRAPH {
            self.disclosed = lines(&self.mere, &view);
        }
        let kind = if scope == MERE_GRAPH {
            session_item::SESSION_ITEM_SOURCE
        } else {
            SESSIONS_SOURCE
        };
        let frame = card_projection(
            request.version,
            &cards,
            request.session.clone(),
            kind,
            epoch,
            revision,
        )?;
        let resources = cards
            .into_iter()
            .flat_map(|c| std::iter::once(c.bytes).chain(c.media))
            .map(|bytes| (ContentHash::of(&bytes), bytes))
            .collect();
        self.resources.insert(request.session.0, resources);
        Ok(frame)
    }
}
impl PresentationSource for CausalEndpoint {
    type Error = String;
    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, String> {
        self.check()?;
        if request.session.0 == MERE_MEDIA {
            if let Some(bytes) = self.media.read(&self.graph, request.resource)? {
                return Ok(ResourceResponse {
                    session: request.session,
                    resource: request.resource,
                    bytes,
                });
            }
        }
        let bytes = self
            .resources
            .get(&request.session.0)
            .and_then(|items| items.get(&request.resource))
            .cloned()
            .ok_or("resource was not disclosed by this session's latest snapshot")?;
        Ok(ResourceResponse {
            session: request.session,
            resource: request.resource,
            bytes,
        })
    }
}
impl IntentSink for CausalEndpoint {
    type Error = String;
    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, String> {
        self.check()?;
        Ok(self
            .invoke_checked(intent)
            .unwrap_or_else(|reason| IntentResult::Rejected { reason }))
    }
}
impl ProjectionNoticeSource for CausalEndpoint {
    type Error = String;
    fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, String> {
        self.check()?;
        let (history, group) = self.graph.generation();
        let generation = (history, group, self.media.revision, self.attached);
        if self.polled == Some(generation) {
            return Ok(None);
        }
        let view = self.view()?;
        for scope in [MERE_SESSIONS, MERE_GRAPH, MERE_MEDIA] {
            let (epoch, revision) = self.position(scope, &view);
            if self.seen.insert(scope.into(), (epoch, revision)) != Some((epoch, revision)) {
                return Ok(Some(CarrierNotice {
                    session: ProjectionSession(scope.into()),
                    epoch,
                    revision,
                }));
            }
        }
        self.polled = Some(generation);
        Ok(None)
    }
}
impl ResumableProjectionSource for CausalEndpoint {
    type Error = String;
    fn resume(&mut self, request: ResumeRequest) -> Result<ResumeReply, String> {
        self.resume_at(request, chirograph::ProtocolVersion::V1)
    }

    fn resume_at(
        &mut self,
        request: ResumeRequest,
        version: chirograph::ProtocolVersion,
    ) -> Result<ResumeReply, String> {
        let mut descriptor = self.describe();
        descriptor.at_version(version)?;
        let projection = descriptor
            .projections
            .into_iter()
            .find(|p| p.request.session == request.session)
            .ok_or("unknown domain projection")?;
        Ok(chirograph::keyframe_reply(
            &request,
            self.snapshot(projection.request)?,
        ))
    }
}
