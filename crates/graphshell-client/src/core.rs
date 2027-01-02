use std::collections::{BTreeMap, BTreeSet};

use chirograph::{
    AdvertisedAction, CapabilityProfile, CarrierNotice, CarrierRequestBody, CarrierResponseBody,
    EndpointDescriptor, IntentInvocation, IntentResult, ProjectionRequest, ProjectionSession,
    QueryRequest, QueryResponse, ResourceRequest, ResourceResponse,
};
use sceno::InstanceId;
use serde::Serialize;

use crate::action_draft::{ActionDraft, ActionDraftTarget};
use crate::session::unexpected;
use crate::{ClientState, PresentationResolution, ResolvedPresentation, ResumeApplication};

pub const RESUME_ATTEMPTS: u8 = 4;

#[must_use = "a core that asked for something is waiting to be driven"]
#[derive(Debug)]
pub enum Progress<T> {
    Ask(CarrierRequestBody),
    Done(T),
    Refused(String),
}

impl<T> Progress<T> {
    pub fn request(&self) -> Option<&CarrierRequestBody> {
        match self {
            Progress::Ask(body) => Some(body),
            Progress::Done(_) | Progress::Refused(_) => None,
        }
    }

    pub fn done(self) -> Option<T> {
        match self {
            Progress::Ask(_) | Progress::Refused(_) => None,
            Progress::Done(value) => Some(value),
        }
    }
}

#[derive(Debug)]
pub enum Outcome {
    Descriptor(Box<EndpointDescriptor>),
    Mounted(ProjectionSession),
    Resnapshotted,
    Resolved(Box<ResolvedPresentation>),
    MediaResource(Box<ResourceResponse>),
    PartChunk(Box<chirograph::ResourceChunkResponse>),
    Intent(Box<IntentResult>),
    QueryPage(Box<QueryResponse>),
    Changed(bool),
    Closed,
}

enum Pending {
    Rediscover,
    Mount {
        request: ProjectionRequest,
    },
    Resnapshot {
        session: ProjectionSession,
        request: ProjectionRequest,
    },
    Resolve {
        session: ProjectionSession,
        instance: InstanceId,
        request: ResourceRequest,
    },
    MediaResource {
        request: ResourceRequest,
    },
    PartChunk(chirograph::ResourceChunkRequest),
    Intent,
    Query {
        assembly: Box<chirograph::QueryAssembly>,
        request: QueryRequest,
    },
    Resume {
        notice: CarrierNotice,
        attempts: u8,
    },
    PollDiscover,
    Close,
}

pub struct SessionCore {
    client: ClientState,
    profile: CapabilityProfile,
    descriptor: EndpointDescriptor,
    mounted: BTreeSet<ProjectionSession>,
    requests: BTreeMap<ProjectionSession, ProjectionRequest>,
    pending: Option<Pending>,
}

impl SessionCore {
    pub fn discover_request() -> CarrierRequestBody {
        CarrierRequestBody::Discover
    }

    pub fn from_descriptor(descriptor: EndpointDescriptor, profile: CapabilityProfile) -> Self {
        Self {
            client: ClientState::default(),
            profile,
            descriptor,
            mounted: BTreeSet::new(),
            requests: BTreeMap::new(),
            pending: None,
        }
    }

    pub fn descriptor(&self) -> &EndpointDescriptor {
        &self.descriptor
    }

    pub fn client(&self) -> &ClientState {
        &self.client
    }

    pub fn client_mut(&mut self) -> &mut ClientState {
        &mut self.client
    }

    pub fn profile(&self) -> &CapabilityProfile {
        &self.profile
    }

    pub fn is_awaiting(&self) -> bool {
        self.pending.is_some()
    }

    pub fn mounted_sessions(&self) -> impl Iterator<Item = &ProjectionSession> {
        self.mounted.iter()
    }

    pub fn forget(&mut self, session: &ProjectionSession) {
        self.mounted.remove(session);
        self.requests.remove(session);
        self.client.forget_session(session);
    }

    pub(crate) fn abandon(&mut self) {
        self.pending = None;
    }

    pub fn disconnect(&mut self) {
        self.pending = None;
        for session in self.mounted.iter() {
            self.client.mark_disconnected(session);
        }
    }

    pub fn lapse(&mut self, status: chirograph::SessionStatus) {
        self.pending = None;
        for session in self.mounted.iter() {
            match status {
                chirograph::SessionStatus::Expired => self.client.mark_expired(session),
                _ => self.client.mark_revoked(session),
            }
        }
    }

    pub fn purge(&mut self) {
        let sessions: Vec<ProjectionSession> = self.mounted.iter().cloned().collect();
        for session in sessions {
            self.client.forget_session(&session);
        }
        self.mounted.clear();
        self.requests.clear();
        self.pending = None;
    }

    pub fn mount(&mut self, offer_index: usize) -> Result<Progress<Outcome>, String> {
        let request = self
            .descriptor
            .projections
            .get(offer_index)
            .map(|offer| offer.request.clone())
            .ok_or_else(|| format!("endpoint has no projection {offer_index}"))?;
        self.begin(
            Pending::Mount {
                request: request.clone(),
            },
            CarrierRequestBody::Snapshot(request),
        )
    }

    pub fn resnapshot(&mut self, session: &ProjectionSession) -> Result<Progress<Outcome>, String> {
        if self.client.mounted(session).is_some_and(|mounted| {
            matches!(
                mounted.status,
                chirograph::SessionStatus::Expired | chirograph::SessionStatus::Revoked
            )
        }) {
            return Err("owner projection is not live".into());
        }
        let request = self
            .requests
            .get(session)
            .cloned()
            .ok_or_else(|| format!("Graphshell did not mount {}", session.0))?;
        self.begin(
            Pending::Resnapshot {
                session: session.clone(),
                request: request.clone(),
            },
            CarrierRequestBody::Snapshot(request),
        )
    }

    pub fn resolve(
        &mut self,
        session: &ProjectionSession,
        instance: InstanceId,
    ) -> Result<Progress<Outcome>, String> {
        match self
            .client
            .resolve(session, instance, &self.profile)
            .map_err(|error| format!("could not resolve {}: {error:?}", session.0))?
        {
            PresentationResolution::Ready(presentation) => {
                Ok(Progress::Done(Outcome::Resolved(Box::new(presentation))))
            },
            PresentationResolution::NeedsResource(request) => {
                if self.client.mounted(session).is_some_and(|mounted| {
                    matches!(
                        mounted.status,
                        chirograph::SessionStatus::Expired | chirograph::SessionStatus::Revoked
                    )
                }) {
                    return Err("owner projection is not live".into());
                }
                self.begin(
                    Pending::Resolve {
                        session: session.clone(),
                        instance,
                        request: request.clone(),
                    },
                    CarrierRequestBody::Resource(request),
                )
            },
        }
    }

    pub(crate) fn part_chunk(
        &mut self,
        request: chirograph::ResourceChunkRequest,
    ) -> Result<Progress<Outcome>, String> {
        if !self
            .client
            .mounted(&request.session)
            .is_some_and(|s| s.status == chirograph::SessionStatus::Live)
        {
            return Err("owner projection is not live".into());
        }
        self.begin(
            Pending::PartChunk(request.clone()),
            CarrierRequestBody::ResourceChunk(request),
        )
    }

    pub fn media_resource(
        &mut self,
        session: &ProjectionSession,
        instance: InstanceId,
        index: usize,
    ) -> Result<Progress<Outcome>, String> {
        if self.client.mounted(session).is_some_and(|mounted| {
            matches!(
                mounted.status,
                chirograph::SessionStatus::Expired | chirograph::SessionStatus::Revoked
            )
        }) {
            return Err("owner projection is not live".into());
        }
        let resolved = self
            .client
            .resolve(session, instance, &self.profile)
            .map_err(|e| format!("media card is unavailable: {e:?}"))?;
        let crate::PresentationResolution::Ready(resolved) = resolved else {
            return Err("Resolve the advertised card before reading its media.".into());
        };
        let crate::ResolvedContent::PortableCard(card) = resolved.content else {
            return Err("Only a portable card may disclose this media role.".into());
        };
        let resource = *card
            .media
            .get(index)
            .ok_or("The card does not disclose that media role.")?;
        let request = ResourceRequest {
            session: session.clone(),
            resource,
        };
        self.begin(
            Pending::MediaResource {
                request: request.clone(),
            },
            CarrierRequestBody::Resource(request),
        )
    }

    pub fn query(&mut self, request: QueryRequest) -> Progress<Outcome> {
        let body = CarrierRequestBody::Query(request.clone());
        self.begin(
            Pending::Query {
                request,
                assembly: Box::default(),
            },
            body,
        )
        .unwrap_or_else(Progress::Refused)
    }

    pub fn invoke<T: Serialize>(
        &mut self,
        session: &ProjectionSession,
        target: InstanceId,
        action: &AdvertisedAction,
        payload: &T,
    ) -> Result<Progress<Outcome>, String> {
        let payload = chirograph::wire::encode(payload)
            .map_err(|error| format!("could not encode intent payload: {error}"))?;
        self.invoke_encoded(session, target, action, payload)
    }

    pub fn invoke_encoded(
        &mut self,
        session: &ProjectionSession,
        target: InstanceId,
        action: &AdvertisedAction,
        payload: Vec<u8>,
    ) -> Result<Progress<Outcome>, String> {
        let ack = self
            .client
            .acknowledgement(session)
            .ok_or_else(|| format!("Graphshell did not acknowledge {}", session.0))?;
        self.submit_command(
            &ActionDraftTarget {
                session: session.clone(),
                target,
                observed_epoch: ack.epoch,
                observed_revision: ack.revision,
            },
            action,
            &action.command_invocation(payload),
        )
    }

    pub fn submit_action_draft(
        &mut self,
        target: &ActionDraftTarget,
        draft: &mut ActionDraft,
    ) -> Result<Progress<Outcome>, String> {
        let composed = draft
            .invocation(target)
            .map_err(|error| format!("could not compose advertised action: {error}"))?;
        self.submit_command(
            target,
            draft.action(),
            &draft.action().command_invocation(composed.payload),
        )
    }

    pub fn submit_command(
        &mut self,
        target: &ActionDraftTarget,
        offered: &AdvertisedAction,
        command: &hest::Invocation,
    ) -> Result<Progress<Outcome>, String> {
        self.ensure_idle()?;
        let ack = self
            .client
            .acknowledgement(&target.session)
            .ok_or("projection unavailable")?;
        if (ack.epoch, ack.revision) != (target.observed_epoch, target.observed_revision) {
            return Err("action target is stale".into());
        }
        let advertised = self
            .live_actions(&target.session, target.target)?
            .iter()
            .find(|candidate| *candidate == offered)
            .cloned()
            .ok_or("action is no longer advertised for the selected presentation")?;
        let invocation = IntentInvocation::from_command(
            command,
            &advertised,
            target.session.clone(),
            target.target,
            target.observed_epoch,
            target.observed_revision,
        )
        .map_err(|error| format!("could not bind advertised command: {error:?}"))?;
        self.begin(Pending::Intent, CarrierRequestBody::Intent(invocation))
    }

    pub fn current_actions(
        &self,
        session: &ProjectionSession,
        target: InstanceId,
    ) -> Result<Vec<AdvertisedAction>, String> {
        Ok(self.live_actions(session, target)?.to_vec())
    }

    pub fn live_actions(
        &self,
        session: &ProjectionSession,
        target: InstanceId,
    ) -> Result<&chirograph::SharedActions, String> {
        if !self.mounted.contains(session) {
            return Err(format!("Graphshell did not mount {}", session.0));
        }
        let mounted = self.client.mounted(session).ok_or("owner is unavailable")?;
        if mounted.status != chirograph::SessionStatus::Live {
            return Err("owner projection is not live".into());
        }
        if mounted.scene.active_item(target).is_none() {
            return Err("owner action target is unavailable".into());
        }
        if mounted.scene.fold_effect().is_hidden(target) {
            return Err("owner action target is hidden".into());
        }
        let offer = self
            .client
            .offers_for(session, target)
            .and_then(|offers| {
                offers
                    .iter()
                    .find(|offer| self.profile.supports(offer.requires))
            })
            .ok_or("owner target has no supported presentation")?;
        Ok(&offer.semantics.actions)
    }

    /// The owner adapter supplies the advertisement it implements.
    /// Find that complete offer in this showing, not at a saved index.
    /// The resulting reference is inert until freshly resolved on use.
    pub fn save_projected_action(
        &self,
        target: &ActionDraftTarget,
        expected: &AdvertisedAction,
        provider: &hest::declarations::Provider,
        catalog: &hest::declarations::Catalog,
        rule: hest::declarations::ProviderRule,
        keep_label: bool,
    ) -> Result<hest::declarations::Saved, String> {
        let ack = self
            .client
            .acknowledgement(&target.session)
            .ok_or("projection unavailable")?;
        if (ack.epoch, ack.revision) != (target.observed_epoch, target.observed_revision) {
            return Err("action target is stale".into());
        }
        let actions = self.live_actions(&target.session, target.target)?;
        let key = (0..actions.len())
            .find_map(|i| actions.verified(i, catalog, provider, expected))
            .ok_or("no current qualified operation")?;
        catalog
            .save(key, rule, keep_label)
            .map_err(|e| format!("cannot save action: {e:?}"))
    }

    /// Rebind a saved use to this showing. The caller selects the admitted
    /// default and asks the owner again at dispatch. A prompt can compare
    /// the returned resolution with the generation originally shown.
    pub fn resolve_projected_action(
        &self,
        target: &ActionDraftTarget,
        saved: &hest::declarations::Saved,
        expected: &AdvertisedAction,
        provider: &hest::declarations::Provider,
        catalog: &hest::declarations::Catalog,
        default: &str,
    ) -> Result<hest::declarations::Resolution, String> {
        let resolution = catalog
            .resolve(saved, default)
            .map_err(|e| format!("cannot resolve action: {e:?}"))?;
        if resolution.operation != provider.operation
            || resolution.provider != provider.key
            || resolution.generation != provider.generation
            || resolution.implementation != provider.implementation
        {
            return Err("changed action provider".into());
        }
        self.save_projected_action(
            target,
            expected,
            provider,
            catalog,
            saved.provider.clone(),
            false,
        )?;
        Ok(resolution)
    }

    pub fn open_action_draft(
        &self,
        session: &ProjectionSession,
        target: InstanceId,
        intent: &str,
    ) -> Result<(ActionDraft, ActionDraftTarget), String> {
        let action = self
            .live_actions(session, target)?
            .iter()
            .find(|action| action.intent.0 == intent)
            .cloned()
            .ok_or_else(|| {
                format!(
                    "intent {intent} was not advertised for {} in {}",
                    target.0, session.0
                )
            })?;
        if action.input_form.is_none() {
            return Err(format!(
                "intent {intent} does not advertise a bounded action form"
            ));
        }
        let acknowledgement = self
            .client
            .acknowledgement(session)
            .ok_or_else(|| format!("Graphshell did not acknowledge {}", session.0))?;
        Ok((
            ActionDraft::new(action),
            ActionDraftTarget {
                session: session.clone(),
                target,
                observed_epoch: acknowledgement.epoch,
                observed_revision: acknowledgement.revision,
            },
        ))
    }

    pub fn resume_from_notice(
        &mut self,
        notice: CarrierNotice,
    ) -> Result<Progress<Outcome>, String> {
        self.resume_step(notice, 0)
    }

    pub fn resume_session(
        &mut self,
        session: &ProjectionSession,
    ) -> Result<Progress<Outcome>, String> {
        self.ensure_idle()?;
        let request = self
            .client
            .resume_request(session)
            .ok_or_else(|| format!("Graphshell did not acknowledge {}", session.0))?;
        let notice = CarrierNotice {
            session: request.session.clone(),
            epoch: request.epoch,
            revision: request.revision,
        };
        self.client.mark_stale(session);
        self.begin(
            Pending::Resume {
                notice,
                attempts: 0,
            },
            CarrierRequestBody::Resume(request),
        )
    }

    pub fn rediscover(&mut self) -> Progress<Outcome> {
        self.begin(Pending::Rediscover, CarrierRequestBody::Discover)
            .unwrap_or_else(Progress::Refused)
    }

    pub fn poll(&mut self) -> Progress<Outcome> {
        self.begin(Pending::PollDiscover, CarrierRequestBody::Discover)
            .unwrap_or_else(Progress::Refused)
    }

    pub fn close(&mut self) -> Progress<Outcome> {
        self.begin(Pending::Close, CarrierRequestBody::Close)
            .unwrap_or_else(Progress::Refused)
    }

    pub fn on_response(&mut self, body: CarrierResponseBody) -> Result<Progress<Outcome>, String> {
        let pending = self
            .pending
            .take()
            .ok_or_else(|| "Graphshell received an answer it did not ask for".to_string())?;
        match pending {
            Pending::Rediscover => match body {
                CarrierResponseBody::Descriptor(descriptor) => {
                    self.descriptor = descriptor.clone();
                    Ok(Progress::Done(Outcome::Descriptor(Box::new(descriptor))))
                },
                other => Err(unexpected("descriptor", &other)),
            },
            Pending::Mount { request } => match body {
                CarrierResponseBody::Snapshot(snapshot) => {
                    let session = self.apply_snapshot(*snapshot, request)?;
                    Ok(Progress::Done(Outcome::Mounted(session)))
                },
                other => Err(unexpected("snapshot", &other)),
            },
            Pending::Resnapshot { session, request } => match body {
                CarrierResponseBody::Snapshot(snapshot) => {
                    let terminal_status = self
                        .client
                        .mounted(&session)
                        .map(|mounted| mounted.status)
                        .filter(|status| {
                            matches!(
                                status,
                                chirograph::SessionStatus::Expired
                                    | chirograph::SessionStatus::Revoked
                            )
                        });
                    self.apply_snapshot(*snapshot, request)?;
                    match terminal_status {
                        Some(chirograph::SessionStatus::Revoked) => {
                            self.client.mark_revoked(&session);
                        },
                        Some(chirograph::SessionStatus::Expired) => {
                            self.client.mark_expired(&session);
                        },
                        _ => {},
                    }
                    Ok(Progress::Done(Outcome::Resnapshotted))
                },
                other => Err(unexpected("snapshot", &other)),
            },
            Pending::Resolve {
                session,
                instance,
                request,
            } => match body {
                CarrierResponseBody::Resource(response) => {
                    if !response.matches_request(&request) {
                        return Err(
                            "The resource response has another scope or content address.".into(),
                        );
                    }
                    self.client
                        .apply_resource(response)
                        .map_err(|error| format!("resource was rejected: {error:?}"))?;
                    self.resolve(&session, instance)
                },
                other => Err(unexpected("resource", &other)),
            },
            Pending::PartChunk(request) => match body {
                CarrierResponseBody::ResourceChunk(response)
                    if response.session == request.session
                        && response.resource == request.resource
                        && response.offset == request.offset =>
                {
                    Ok(Progress::Done(Outcome::PartChunk(response)))
                },
                other => Err(unexpected("part resource", &other)),
            },
            Pending::MediaResource { request } => match body {
                CarrierResponseBody::Resource(response) => {
                    if !response.matches_request(&request) {
                        return Err(
                            "The media response has another scope or content address.".into()
                        );
                    }
                    let Some(mounted) = self.client.mounted(&request.session) else {
                        return Err("owner projection is unavailable".into());
                    };
                    if matches!(
                        mounted.status,
                        chirograph::SessionStatus::Expired | chirograph::SessionStatus::Revoked
                    ) {
                        return Err("owner projection is not live".into());
                    }
                    Ok(Progress::Done(Outcome::MediaResource(Box::new(response))))
                },
                other => Err(unexpected("media resource", &other)),
            },
            Pending::Intent => match body {
                CarrierResponseBody::Intent(result) => {
                    Ok(Progress::Done(Outcome::Intent(Box::new(result))))
                },
                other => Err(unexpected("intent result", &other)),
            },
            Pending::Query {
                request,
                mut assembly,
            } => {
                let delivery = match body {
                    CarrierResponseBody::Query(page) => chirograph::QueryDelivery::Page(*page),
                    CarrierResponseBody::QueryV3(fragment) => {
                        chirograph::QueryDelivery::Fragment(*fragment)
                    },
                    other => return Err(unexpected("query page", &other)),
                };
                match assembly.receive(&request, delivery)? {
                    chirograph::QueryStep::Page(page) => {
                        Ok(Progress::Done(Outcome::QueryPage(Box::new(page))))
                    },
                    chirograph::QueryStep::More(request) => {
                        let body = CarrierRequestBody::Query(request.clone());
                        self.begin(Pending::Query { request, assembly }, body)
                    },
                }
            },
            Pending::Resume { notice, attempts } => match body {
                CarrierResponseBody::Resume(reply) => {
                    let applied =
                        self.client
                            .apply_resume(&notice.session, reply)
                            .map_err(|error| {
                                format!(
                                    "Graphshell rejected resume for {}: {error:?}",
                                    notice.session.0
                                )
                            })?;
                    match applied {
                        ResumeApplication::Current(_) | ResumeApplication::Applied(_) => {
                            Ok(Progress::Done(Outcome::Changed(true)))
                        },
                        ResumeApplication::Resynchronize(next) => {
                            let attempts = attempts + 1;
                            if attempts >= RESUME_ATTEMPTS {
                                return Err(format!(
                                    "endpoint did not produce an applicable resume after {RESUME_ATTEMPTS} attempts"
                                ));
                            }
                            self.begin(
                                Pending::Resume { notice, attempts },
                                CarrierRequestBody::Resume(next),
                            )
                        },
                    }
                },
                other => Err(unexpected("resume reply", &other)),
            },
            Pending::PollDiscover => match body {
                CarrierResponseBody::Descriptor(_) => Ok(Progress::Done(Outcome::Changed(false))),
                other => Err(unexpected("descriptor", &other)),
            },
            Pending::Close => match body {
                CarrierResponseBody::Closed => {
                    self.purge();
                    Ok(Progress::Done(Outcome::Closed))
                },
                other => Err(unexpected("session close", &other)),
            },
        }
    }

    fn ensure_idle(&self) -> Result<(), String> {
        if self.is_awaiting() {
            return Err("Graphshell is awaiting the endpoint's answer".into());
        }
        Ok(())
    }

    fn begin(
        &mut self,
        pending: Pending,
        body: CarrierRequestBody,
    ) -> Result<Progress<Outcome>, String> {
        self.ensure_idle()?;
        self.pending = Some(pending);
        Ok(Progress::Ask(body))
    }

    fn resume_step(
        &mut self,
        notice: CarrierNotice,
        attempts: u8,
    ) -> Result<Progress<Outcome>, String> {
        let acknowledged = self
            .client
            .acknowledgement(&notice.session)
            .ok_or_else(|| format!("revision notice names unknown session {}", notice.session.0))?;
        if notice.epoch == acknowledged.epoch && notice.revision <= acknowledged.revision {
            return Ok(Progress::Done(Outcome::Changed(false)));
        }
        self.ensure_idle()?;
        self.client.mark_stale(&notice.session);
        let Some(request) = self.client.resume_request(&notice.session) else {
            return Ok(Progress::Done(Outcome::Changed(false)));
        };
        self.begin(
            Pending::Resume { notice, attempts },
            CarrierRequestBody::Resume(request),
        )
    }

    fn apply_snapshot(
        &mut self,
        snapshot: chirograph::ProjectionSnapshot,
        request: ProjectionRequest,
    ) -> Result<ProjectionSession, String> {
        if snapshot.version != request.version || !request.version.supported() {
            return Err("projection version disagrees with request".into());
        }
        if snapshot.session != request.session {
            return Err(format!(
                "endpoint snapshot changed session {} to {}",
                request.session.0, snapshot.session.0
            ));
        }
        let session = snapshot.session.clone();
        self.client
            .apply_snapshot(snapshot)
            .map_err(|error| format!("Graphshell rejected {session:?}: {error:?}"))?;
        self.mounted.insert(session.clone());
        self.requests.insert(session.clone(), request);
        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chirograph::{
        EndpointDescriptor, ProjectionDiff, ProjectionOffer, ProjectionRequest, ProtocolVersion,
        ResumeReply,
    };
    use sceno::score::{Arrangement, Score};
    use scenotime::{Revision, SceneDiff, SceneEpoch};

    fn request_for(session: &ProjectionSession) -> ProjectionRequest {
        ProjectionRequest {
            version: ProtocolVersion::V1,
            session: session.clone(),
            score: Score::new(Arrangement::Spiral(Default::default())),
        }
    }

    fn descriptor_with_one_offer() -> EndpointDescriptor {
        let session = ProjectionSession("fixture:one".into());
        EndpointDescriptor {
            label: "fixture endpoint".into(),
            projections: vec![ProjectionOffer {
                label: "one".into(),
                request: request_for(&session),
            }],
        }
    }

    fn core() -> SessionCore {
        SessionCore::from_descriptor(descriptor_with_one_offer(), CapabilityProfile::default())
    }

    #[test]
    fn mounting_asks_for_a_snapshot_without_any_carrier() {
        let mut core = core();
        assert!(!core.is_awaiting());
        let progress = core.mount(0).expect("offer 0 exists");
        assert!(
            matches!(progress.request(), Some(CarrierRequestBody::Snapshot(_))),
            "mount asks for a snapshot first"
        );
        assert!(core.is_awaiting(), "the core is now waiting on an answer");
    }

    #[test]
    fn mounting_an_offer_that_does_not_exist_asks_nothing() {
        let mut core = core();
        let error = core.mount(7).expect_err("there is no offer 7");
        assert!(error.contains("no projection 7"), "{error}");
        assert!(
            !core.is_awaiting(),
            "a rejected start must not leave an operation armed"
        );
    }

    #[test]
    fn an_unsolicited_answer_is_refused() {
        let mut core = core();
        let error = core
            .on_response(CarrierResponseBody::Closed)
            .expect_err("nothing was asked");
        assert!(error.contains("did not ask for"), "{error}");
    }

    #[test]
    fn the_wrong_answer_shape_is_named() {
        let mut core = core();
        let _ = core.mount(0).expect("offer 0 exists");
        let error = core
            .on_response(CarrierResponseBody::Closed)
            .expect_err("a close is not a snapshot");
        assert!(error.contains("expected snapshot"), "{error}");
        assert!(error.contains("a session close"), "{error}");
    }

    #[test]
    fn a_notice_for_an_unknown_session_is_refused() {
        let mut core = core();
        let notice = CarrierNotice {
            session: ProjectionSession("never-mounted".into()),
            epoch: SceneEpoch(1),
            revision: Revision(2),
        };
        let error = core
            .resume_from_notice(notice)
            .expect_err("the session was never mounted");
        assert!(error.contains("unknown session"), "{error}");
        assert!(!core.is_awaiting());
    }

    #[test]
    fn closing_asks_before_it_purges() {
        let mut core = core();
        let progress = core.close();
        assert!(matches!(
            progress.request(),
            Some(CarrierRequestBody::Close)
        ));
        assert!(core.is_awaiting());
        let done = core
            .on_response(CarrierResponseBody::Closed)
            .expect("close was answered");
        assert!(matches!(done, Progress::Done(Outcome::Closed)));
        assert!(!core.is_awaiting());
    }
    fn media_core() -> (SessionCore, ProjectionSession, Vec<u8>, Vec<u8>) {
        use chirograph::{
            BoundsRelationship, CachePolicy, CacheRetention, PortableCardV1, PresentationBinding,
            PresentationCapability, PresentationCodec, PresentationKey, PresentationManifest,
            PresentationOffer, PresentationSemantics, ProjectionSnapshot, SemanticRole,
        };
        use sceno::{
            Footprint, ProjectedItem, Representation, Scene, Size2, SourceRef, Transform2,
        };
        let mut core = SessionCore::from_descriptor(
            descriptor_with_one_offer(),
            CapabilityProfile::new([PresentationCapability::PortableCard]),
        );
        let session = core.descriptor.projections[0].request.session.clone();
        let media = b"opaque owner-disclosed material".to_vec();
        let card = serde_json::to_vec(&PortableCardV1 {
            title: "Session".into(),
            values: vec![],
            badges: vec![],
            media: vec![chirograph::ContentHash::of(&media)],
        })
        .unwrap();
        let mut scene = Scene::new();
        let source = scene.intern_source(SourceRef::new("session", "one"));
        scene.items.push(ProjectedItem {
            source,
            space: Scene::WORLD,
            transform: Transform2::translation(0., 0.),
            footprint: Footprint::Rect {
                size: Size2::new(120., 80.),
            },
            representation: Representation::Glyph,
            layer: 0,
            visible: true,
            hit: None,
            channels: vec![],
        });
        let key = PresentationKey("one".into());
        let mut presentation = PresentationManifest::default();
        presentation.bindings.push(PresentationBinding {
            instance: InstanceId(0),
            key: key.clone(),
        });
        presentation.offers.insert(
            key,
            vec![
                PresentationOffer {
                    codec: PresentationCodec::PortableCardV1,
                    resource: chirograph::ContentHash::of(&card),
                    byte_size: card.len() as u64,
                    requires: PresentationCapability::PortableCard,
                    semantics: PresentationSemantics {
                        label: "Session".into(),
                        role: SemanticRole::Article,
                        bounds: BoundsRelationship::FillFootprint,
                        actions: vec![],
                    },
                },
                PresentationOffer {
                    codec: PresentationCodec::NativeGlyphV1,
                    resource: chirograph::ContentHash::of(b"other advertised resource"),
                    byte_size: b"other advertised resource".len() as u64,
                    requires: PresentationCapability::NativeGlyph,
                    semantics: PresentationSemantics {
                        label: "Other representation".into(),
                        role: SemanticRole::Graphic,
                        bounds: BoundsRelationship::FillFootprint,
                        actions: vec![],
                    },
                },
            ],
        );
        let _ = core.mount(0).unwrap();
        let _ = core
            .on_response(CarrierResponseBody::Snapshot(Box::new(
                ProjectionSnapshot {
                    version: ProtocolVersion::V1,
                    session: session.clone(),
                    scene: scenotime::SceneSnapshot::from_dense(SceneEpoch(1), Revision(1), scene)
                        .unwrap(),
                    presentation,
                    cache_policy: CachePolicy {
                        retention: CacheRetention::MemoryOnly,
                        expires_at_ms: None,
                        purge_on_revocation: true,
                    },
                },
            )))
            .unwrap();
        (core, session, card, media)
    }

    #[test]
    fn an_unagreed_minor_cannot_replace_or_resume_a_mount() {
        let (mut core, id, _, _) = media_core();
        let original = core.client.mounted(&id).unwrap().clone();
        let other = chirograph::ProjectionSnapshot {
            version: ProtocolVersion::V1_4,
            session: id.clone(),
            scene: original.scene.clone(),
            presentation: original.presentation.clone(),
            cache_policy: original.cache_policy.clone(),
        };
        assert!(
            core.apply_snapshot(other.clone(), request_for(&id))
                .is_err()
        );
        assert!(
            core.client
                .apply_resume(&id, ResumeReply::Snapshot(Box::new(other)))
                .is_err()
        );
        assert_eq!(core.client.mounted(&id), Some(&original));
        assert!(core.client.offers_for(&id, InstanceId(u32::MAX)).is_none());
    }

    #[test]
    fn saving_and_rebinding_check_the_whole_offer_and_the_current_showing() {
        use chirograph::{
            IntentEffect, IntentReference, PresentationCapability, ProjectionSnapshot,
            SharedActions,
        };
        use hest::declarations::*;
        let (old, id, _, _) = media_core();
        let original = old.client.mounted(&id).unwrap();
        let mut descriptor = descriptor_with_one_offer();
        descriptor.projections[0].request.version = ProtocolVersion::V1_4;
        let request = descriptor.projections[0].request.clone();
        let mut core = SessionCore::from_descriptor(
            descriptor,
            CapabilityProfile::new([PresentationCapability::PortableCard]),
        );
        let mut presentation = original.presentation.clone();
        let expected = AdvertisedAction {
            intent: IntentReference("open".into()),
            label: "Open".into(),
            explanation: "Inspect".into(),
            payload_schema: "address/v1".into(),
            effect: IntentEffect::Curation,
            input_form: None,
            icon: None,
        };
        let mut other = expected.clone();
        other.explanation = "Open elsewhere".into();
        let op = Reference::first("test:inspect");
        let mut actions = SharedActions::from(vec![other.clone(), expected.clone()]);
        actions.link(1, op.clone()).unwrap();
        presentation.offers.values_mut().next().unwrap()[0]
            .semantics
            .actions = actions;
        let snap = ProjectionSnapshot {
            version: request.version,
            session: id.clone(),
            scene: original.scene.clone(),
            presentation,
            cache_policy: original.cache_policy.clone(),
        };
        let bytes = chirograph::envelope::seal(&snap).unwrap();
        core.apply_snapshot(chirograph::envelope::open(&bytes).unwrap(), request)
            .unwrap();
        let mut target = ActionDraftTarget {
            session: id.clone(),
            target: InstanceId(0),
            observed_epoch: SceneEpoch(1),
            observed_revision: Revision(1),
        };
        let mut catalog = Catalog::default();
        let signature = Signature {
            kind: Kind::Command {
                input: expected.payload_schema.clone(),
                result: None,
                effect: hest::EffectClass::Curation,
                destructive: false,
            },
            subjects: vec![],
            wit: None,
        };
        let provider = Provider {
            key: "one".into(),
            implementation: Version::FIRST,
            generation: 1,
            operation: op.clone(),
            signature: signature.clone(),
        };
        assert_eq!(core.live_actions(&id, target.target).unwrap().len(), 2);
        let save = |catalog: &Catalog, a: &AdvertisedAction| {
            core.save_projected_action(&target, a, &provider, catalog, ProviderRule::Follow, true)
        };
        assert!(save(&catalog, &expected).is_err());
        catalog
            .publish(
                Package {
                    schema: 1,
                    owner: "test".into(),
                    declarations: vec![Declaration {
                        operation: op,
                        meaning: "Inspect".into(),
                        signature,
                        label: "Open".into(),
                        accepts: Default::default(),
                        retain_label: true,
                    }],
                },
                "test",
                "test",
                |_| true,
            )
            .unwrap();
        catalog.implement(provider.clone()).unwrap();
        assert!(save(&catalog, &other).is_err());
        let saved = save(&catalog, &expected).unwrap();
        let resolve = |target: &ActionDraftTarget, catalog: &Catalog| {
            core.resolve_projected_action(target, &saved, &expected, &provider, catalog, "one")
        };
        assert!(resolve(&target, &catalog).is_ok());
        target.observed_revision = Revision(0);
        assert!(resolve(&target, &catalog).is_err());
        target.observed_revision = Revision(1);
        catalog.remove_provider("one");
        assert!(resolve(&target, &catalog).is_err());
    }

    #[test]
    fn mount_keeps_both_sessions_intact_when_the_reply_names_another_offer() {
        let (mut core, mounted, _, _) = media_core();
        let original = core.client.mounted(&mounted).unwrap().clone();
        let selected = ProjectionSession("fixture:two".into());
        core.descriptor.projections.push(ProjectionOffer {
            label: "two".into(),
            request: request_for(&selected),
        });
        let mut scene = original.scene.clone();
        scene.revision = Revision(2);
        let wrong = chirograph::ProjectionSnapshot {
            version: ProtocolVersion::V1,
            session: mounted.clone(),
            scene,
            presentation: original.presentation.clone(),
            cache_policy: original.cache_policy.clone(),
        };
        let _ = core.mount(1).unwrap();
        assert!(
            core.on_response(CarrierResponseBody::Snapshot(Box::new(wrong)))
                .is_err()
        );
        assert_eq!(core.client.mounted(&mounted), Some(&original));
        assert!(core.client.mounted(&selected).is_none());
        assert_eq!(core.requests[&mounted], request_for(&mounted));
        assert!(!core.requests.contains_key(&selected));
        assert!(core.mount(1).is_ok());
    }

    #[test]
    fn a_carrier_lapse_marks_the_scene() {
        let (mut core, session, card, _) = media_core();
        core.client
            .apply_resource(ResourceResponse::new(session.clone(), card.clone()))
            .unwrap();
        core.lapse(chirograph::SessionStatus::Expired);
        assert_eq!(
            core.client.mounted(&session).unwrap().status,
            chirograph::SessionStatus::Expired
        );
        assert!(core.client.resources.contains_key(&session));

        core.lapse(chirograph::SessionStatus::Revoked);
        assert_eq!(
            core.client.mounted(&session).unwrap().status,
            chirograph::SessionStatus::Revoked
        );
        assert!(!core.client.resources.contains_key(&session));
    }

    #[test]
    fn revoked_resume_purges_bytes_and_keeps_endpoint_actions_closed() {
        let (mut core, session, card, _) = media_core();
        let hash = chirograph::ContentHash::of(&card);
        core.client
            .apply_resource(ResourceResponse::new(session.clone(), card))
            .unwrap();
        assert!(core.client.resources[&session].contains_key(&hash));

        let start = core
            .resume_from_notice(CarrierNotice {
                session: session.clone(),
                epoch: SceneEpoch(1),
                revision: Revision(2),
            })
            .unwrap();
        assert!(matches!(
            start.request(),
            Some(CarrierRequestBody::Resume(_))
        ));
        let replay = ProjectionDiff {
            version: ProtocolVersion::V1,
            session: session.clone(),
            scene: SceneDiff {
                base_engine: None,
                engine_revision: None,
                epoch: SceneEpoch(1),
                base: Revision(1),
                revision: Revision(2),
                operations: Vec::new(),
            },
            presentation: Vec::new(),
            status: Some(chirograph::SessionStatus::Revoked),
        };
        let finished = core
            .on_response(CarrierResponseBody::Resume(ResumeReply::Diffs(vec![
                replay,
            ])))
            .unwrap();

        assert!(matches!(finished, Progress::Done(Outcome::Changed(true))));
        assert_eq!(
            core.client.mounted(&session).unwrap().status,
            chirograph::SessionStatus::Revoked
        );
        assert!(!core.client.resources.contains_key(&session));
        assert!(
            core.current_actions(&session, InstanceId(0))
                .unwrap_err()
                .contains("not live")
        );
    }

    #[test]
    fn late_resource_replies_after_revocation_cannot_repopulate_or_escape() {
        let (mut core, session, card, _) = media_core();
        let request = core.resolve(&session, InstanceId(0)).unwrap();
        assert!(matches!(
            request.request(),
            Some(CarrierRequestBody::Resource(_))
        ));
        core.client.mark_revoked(&session);
        let error = core
            .on_response(CarrierResponseBody::Resource(ResourceResponse::new(
                session.clone(),
                card,
            )))
            .expect_err("a late presentation response after revocation is refused");
        assert!(error.contains("TerminalSession"), "{error}");
        assert!(!core.client.resources.contains_key(&session));

        let (mut core, session, card, media) = media_core();
        core.client
            .apply_resource(ResourceResponse::new(session.clone(), card))
            .unwrap();
        let request = core.media_resource(&session, InstanceId(0), 0).unwrap();
        assert!(matches!(
            request.request(),
            Some(CarrierRequestBody::Resource(resource))
                if resource.resource == chirograph::ContentHash::of(&media)
        ));
        core.client.mark_revoked(&session);
        let error = core
            .on_response(CarrierResponseBody::Resource(ResourceResponse::new(
                session.clone(),
                media,
            )))
            .expect_err("a late card-media response after revocation is refused");
        assert!(error.contains("not live"), "{error}");
    }

    #[test]
    fn media_requires_a_verified_card_and_keeps_owner_bytes_out_of_presentation_cache() {
        let (mut core, session, card, media) = media_core();
        assert!(
            core.media_resource(&session, InstanceId(0), 0)
                .unwrap_err()
                .contains("Resolve")
        );
        let _ = core.resolve(&session, InstanceId(0)).unwrap();
        let _ = core
            .on_response(CarrierResponseBody::Resource(ResourceResponse::new(
                session.clone(),
                card,
            )))
            .unwrap();
        assert!(
            core.media_resource(&session, InstanceId(0), 1)
                .unwrap_err()
                .contains("does not disclose")
        );
        assert!(!core.is_awaiting());
        let requested = core.media_resource(&session, InstanceId(0), 0).unwrap();
        assert!(
            matches!(requested.request(),Some(CarrierRequestBody::Resource(request)) if request.resource==chirograph::ContentHash::of(&media))
        );
        let outcome = core
            .on_response(CarrierResponseBody::Resource(ResourceResponse::new(
                session.clone(),
                media.clone(),
            )))
            .unwrap();
        assert!(
            matches!(outcome,Progress::Done(Outcome::MediaResource(response)) if response.bytes==media)
        );
        assert!(
            !core.client.resources.get(&session).is_some_and(
                |resources| resources.contains_key(&chirograph::ContentHash::of(&media))
            )
        );
    }

    #[test]
    fn resolve_rejects_an_advertised_resource_other_than_the_one_requested() {
        let (mut core, session, _card, _media) = media_core();
        let _ = core.resolve(&session, InstanceId(0)).unwrap();
        let response =
            ResourceResponse::new(session.clone(), b"other advertised resource".to_vec());
        let error = core
            .on_response(CarrierResponseBody::Resource(response))
            .expect_err("a valid but unrequested resource must be refused");
        assert!(
            error.contains("another scope or content address"),
            "{error}"
        );
        assert!(
            !core.is_awaiting(),
            "the refusal starts no follow-up request"
        );
        assert!(
            !core
                .client
                .resources
                .get(&session)
                .is_some_and(|resources| resources
                    .contains_key(&chirograph::ContentHash::of(b"other advertised resource")))
        );
    }

    #[test]
    fn resolve_rejects_the_requested_resource_from_another_session() {
        let (mut core, session, card, _) = media_core();
        let _ = core.resolve(&session, InstanceId(0)).unwrap();
        let response = ResourceResponse::new(ProjectionSession("another-session".into()), card);

        let error = core
            .on_response(CarrierResponseBody::Resource(response))
            .expect_err("the exact requested resource from another session must be refused");
        assert!(
            error.contains("another scope or content address"),
            "{error}"
        );
        assert!(
            !core.is_awaiting(),
            "the refusal starts no follow-up request"
        );
        assert!(
            core.client.resources.is_empty(),
            "wrong-session bytes are never cached"
        );
    }

    #[test]
    fn resolve_rejects_bytes_that_do_not_match_the_requested_content_address() {
        let (mut core, session, card, _) = media_core();
        let _ = core.resolve(&session, InstanceId(0)).unwrap();
        let mut response = ResourceResponse::new(session.clone(), card);
        response.bytes.push(0);

        let error = core
            .on_response(CarrierResponseBody::Resource(response))
            .expect_err("bytes that do not match the requested hash must be refused");
        assert!(
            error.contains("another scope or content address"),
            "{error}"
        );
        assert!(
            !core.is_awaiting(),
            "the refusal starts no follow-up request"
        );
        assert!(
            core.client.resources.is_empty(),
            "corrupt bytes are never cached"
        );
    }

    #[test]
    fn media_refuses_wrong_scope_wrong_hash_and_corrupted_bytes() {
        for failure in 0..3 {
            let (mut core, session, card, media) = media_core();
            let _ = core.resolve(&session, InstanceId(0)).unwrap();
            let _ = core
                .on_response(CarrierResponseBody::Resource(ResourceResponse::new(
                    session.clone(),
                    card,
                )))
                .unwrap();
            let _ = core.media_resource(&session, InstanceId(0), 0).unwrap();
            let mut response = ResourceResponse::new(session, media);
            match failure {
                0 => response.session = ProjectionSession("another".into()),
                1 => response.resource = chirograph::ContentHash::of(b"another"),
                _ => response.bytes.push(0),
            }
            assert!(
                core.on_response(CarrierResponseBody::Resource(response))
                    .unwrap_err()
                    .contains("another scope or content address")
            );
            assert!(!core.is_awaiting());
        }
    }

    #[test]
    fn a_start_while_awaiting_is_refused_and_the_first_stays_answerable() {
        let (mut core, session, card, _) = media_core();
        let _ = core.resolve(&session, InstanceId(0)).unwrap();
        let notice = CarrierNotice {
            session: session.clone(),
            epoch: SceneEpoch(1),
            revision: Revision(2),
        };

        for refusal in [
            core.mount(0),
            core.resnapshot(&session),
            core.resolve(&session, InstanceId(0)),
            core.resume_session(&session),
            core.resume_from_notice(notice),
        ] {
            let error = refusal.expect_err("an operation is awaiting its answer");
            assert!(error.contains("awaiting"), "{error}");
        }
        for refusal in [core.rediscover(), core.poll(), core.close()] {
            assert!(
                matches!(&refusal, Progress::Refused(message) if message.contains("awaiting")),
                "{refusal:?}"
            );
            assert!(refusal.request().is_none() && refusal.done().is_none());
        }
        assert_eq!(
            core.client.mounted(&session).unwrap().status,
            chirograph::SessionStatus::Live,
            "a refused resume does not mark the session stale"
        );

        let answered = core
            .on_response(CarrierResponseBody::Resource(ResourceResponse::new(
                session, card,
            )))
            .expect("the first operation is still the one awaited");
        assert!(matches!(answered, Progress::Done(Outcome::Resolved(_))));
        assert!(!core.is_awaiting());
    }

    #[test]
    fn a_second_media_request_is_refused_while_the_first_awaits() {
        let (mut core, session, card, media) = media_core();
        core.client
            .apply_resource(ResourceResponse::new(session.clone(), card))
            .unwrap();
        let _ = core.media_resource(&session, InstanceId(0), 0).unwrap();
        let error = core
            .media_resource(&session, InstanceId(0), 0)
            .expect_err("one at a time");
        assert!(error.contains("awaiting"), "{error}");

        let answered = core
            .on_response(CarrierResponseBody::Resource(ResourceResponse::new(
                session, media,
            )))
            .unwrap();
        assert!(matches!(
            answered,
            Progress::Done(Outcome::MediaResource(_))
        ));
    }
}
