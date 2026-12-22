use catchment::MereBlobRef;
use chirograph::{
    CarrierRequestBody, CarrierResponseBody, ContentHash, IntentInvocation, IntentResult,
    ProjectionRequest, ProjectionSnapshot, ResourceRequest,
};
use graphshell_door::blob_door::MAX_PART_BYTES;
use graphshell_door::projection::AppBrokerClient;
use kernel::graph::Graph;
use mere_overmap::wire::{self, domain_media};
use ostiary::app_admission::{AppId, AppRouteId};
use ostiary::declaration::AppDeclaration;
use pandect::SessionId;
use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

pub const ATTEMPTS: usize = 4;
pub const MOVED: &str = "the domain changed while it was being edited";

pub trait DomainDoor {
    fn projections(&mut self) -> impl Future<Output = Result<Vec<ProjectionRequest>, String>>;
    fn snapshot(
        &mut self,
        request: ProjectionRequest,
    ) -> impl Future<Output = Result<ProjectionSnapshot, String>>;
    fn resource(
        &mut self,
        request: ResourceRequest,
    ) -> impl Future<Output = Result<Vec<u8>, String>>;
    fn invoke(
        &mut self,
        intent: IntentInvocation,
    ) -> impl Future<Output = Result<IntentResult, String>>;
}

impl DomainDoor for AppBrokerClient {
    async fn projections(&mut self) -> Result<Vec<ProjectionRequest>, String> {
        let opened = self.open_session().await.map_err(err)?;
        Ok(opened
            .descriptor
            .projections
            .into_iter()
            .map(|p| p.request)
            .collect())
    }
    async fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, String> {
        AppBrokerClient::snapshot(self, request).await.map_err(err)
    }
    async fn resource(&mut self, request: ResourceRequest) -> Result<Vec<u8>, String> {
        AppBrokerClient::resource(self, request.session, request.resource)
            .await
            .map_err(err)
    }
    async fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, String> {
        match self
            .request_body(CarrierRequestBody::Intent(intent))
            .await
            .map_err(err)?
        {
            CarrierResponseBody::Intent(result) => Ok(result),
            other => Err(format!("the resident answered an edit with {other:?}")),
        }
    }
}

pub async fn ensure_domain(
    endpoint: &str,
    app: &AppId,
    declaration: &AppDeclaration,
    domain: &str,
) -> Result<String, String> {
    let route =
        AppRouteId::new(crate::resident_reservoir::RESIDENT_RESERVOIR_ROUTE).map_err(err)?;
    let mut reservoir =
        AppBrokerClient::open_declared_route_at(endpoint, app.clone(), route, declaration.clone())
            .await
            .map_err(err)?;
    let persona = reservoir
        .read_cards()
        .await
        .map_err(err)?
        .into_iter()
        .flat_map(|c| c.card.values)
        .find(|v| v.label == "Persona")
        .ok_or("resident did not disclose persona")?
        .value;
    let request = reservoir
        .projections()
        .await?
        .into_iter()
        .next()
        .ok_or("no reservoir projection")?;
    let snapshot = DomainDoor::snapshot(&mut reservoir, request).await?;
    let ensure = crate::resident_reservoir::EnsureMereV1::new(domain);
    let intent = invocation(
        &snapshot,
        crate::resident_reservoir::RESERVOIR_ENSURE_MERE_INTENT,
        chirograph::wire::encode(&ensure).map_err(err)?,
    );
    accepted(reservoir.invoke(intent).await?)?;
    reservoir.close().await.map_err(err)?;
    Ok(persona)
}

pub struct DomainClient<D> {
    door: D,
    domain: String,
    application: String,
    sessions: Option<ProjectionSnapshot>,
    projection: Option<ProjectionSnapshot>,
    envelope: Option<wire::SessionGraphV1>,
}

impl DomainClient<AppBrokerClient> {
    pub async fn open(
        endpoint: &str,
        app: AppId,
        declaration: AppDeclaration,
        domain: &str,
    ) -> Result<Self, String> {
        let application = app.as_str().to_string();
        let route = AppRouteId::new(crate::resident_mere::mere_route_id(domain)).map_err(err)?;
        let door = AppBrokerClient::open_declared_route_at(endpoint, app, route, declaration)
            .await
            .map_err(err)?;
        Ok(Self::over(door, domain, application))
    }

    pub async fn close(self) -> Result<(), String> {
        self.door.close().await.map_err(err)
    }
}

impl<D: DomainDoor> DomainClient<D> {
    pub fn over(door: D, domain: &str, application: String) -> Self {
        Self {
            door,
            domain: domain.into(),
            application,
            sessions: None,
            projection: None,
            envelope: None,
        }
    }

    async fn named(&mut self, name: &str) -> Result<ProjectionSnapshot, String> {
        let request = self
            .door
            .projections()
            .await?
            .into_iter()
            .find(|request| request.session.0 == name)
            .ok_or_else(|| format!("missing {} projection {name}", self.domain))?;
        self.door.snapshot(request).await
    }

    async fn resource(
        &mut self,
        projection: &ProjectionSnapshot,
        resource: ContentHash,
    ) -> Result<Vec<u8>, String> {
        let session = projection.session.clone();
        let bytes = self
            .door
            .resource(ResourceRequest { session, resource })
            .await?;
        if ContentHash::of(&bytes) != resource {
            return Err(format!("{} resource hash mismatch", self.domain));
        }
        Ok(bytes)
    }

    async fn card(
        &mut self,
        projection: &ProjectionSnapshot,
        instance: sceno::InstanceId,
    ) -> Result<chirograph::PortableCardV1, String> {
        let frame = &projection.presentation;
        let offer = frame
            .bindings
            .iter()
            .find(|binding| binding.instance == instance)
            .and_then(|binding| frame.offers.get(&binding.key))
            .and_then(|offers| offers.first())
            .ok_or_else(|| format!("missing {} card", self.domain))?
            .resource;
        serde_json::from_slice(&self.resource(projection, offer).await?).map_err(err)
    }

    pub async fn refresh(&mut self) -> Result<(), String> {
        (self.envelope, self.projection, self.sessions) = (None, None, None);
        let sessions = self.named(wire::MERE_SESSIONS).await?;
        let projection = self.named(wire::MERE_GRAPH).await?;
        if let Some((instance, session)) = sources(&projection, wire::SESSION_ITEM_SOURCE)
            .into_iter()
            .next()
        {
            let card = self.card(&projection, instance).await?;
            let material = *card.media.first().ok_or("missing session material")?;
            let bytes = self.resource(&projection, material).await?;
            let envelope: wire::SessionGraphV1 = serde_json::from_slice(&bytes).map_err(err)?;
            if envelope.schema != wire::SESSION_GRAPH_SCHEMA
                || envelope.epoch != projection.scene.epoch
                || envelope.revision != projection.scene.revision
                || envelope.application != self.application
                || envelope.session.as_uuid().to_string() != session
            {
                return Err(format!(
                    "{} graph belongs to another application/session/revision",
                    self.domain
                ));
            }
            self.envelope = Some(envelope);
        }
        self.sessions = Some(sessions);
        self.projection = Some(projection);
        Ok(())
    }

    pub fn graph(&self) -> Result<Graph, String> {
        match self.envelope.clone() {
            Some(envelope) => envelope.into_graph(),
            None => Ok(Graph::default()),
        }
    }

    pub fn concurrent(&self) -> bool {
        self.projection.as_ref().is_some_and(|projection| {
            let offers = projection.presentation.offers.values().flatten();
            let mut actions = offers.flat_map(|offer| &offer.semantics.actions);
            actions.any(|action| action.intent.0 == wire::RESOLVE_HEADS_INTENT)
        })
    }

    pub async fn heads(&mut self) -> Result<BTreeMap<SessionId, Graph>, String> {
        for _ in 0..ATTEMPTS {
            self.refresh().await?;
            let before = self.revision();
            let graphs = self.read_heads().await?;
            if self.revision() == before {
                return Ok(graphs);
            }
        }
        Err(MOVED.into())
    }

    fn revision(&self) -> Option<u64> {
        self.projection
            .as_ref()
            .map(|projection| projection.scene.revision.0)
    }

    async fn read_heads(&mut self) -> Result<BTreeMap<SessionId, Graph>, String> {
        let attached = self.envelope.as_ref().map(|envelope| envelope.session);
        let mut graphs = BTreeMap::new();
        let ids: Vec<SessionId> = self.session_ids()?.into_iter().map(|(_, id)| id).collect();
        for id in &ids {
            self.attach(*id).await?;
            if self
                .envelope
                .as_ref()
                .is_some_and(|envelope| !envelope.read_only)
            {
                graphs.insert(*id, self.graph()?);
            }
        }
        if let Some(id) = attached.filter(|_| ids.len() > 1) {
            self.attach(id).await?;
        }
        Ok(graphs)
    }

    fn session_ids(&self) -> Result<Vec<(sceno::InstanceId, SessionId)>, String> {
        let sessions = self.sessions.as_ref().ok_or("refresh the domain first")?;
        Ok(sources(sessions, wire::SESSIONS_SOURCE)
            .into_iter()
            .filter_map(|(instance, id)| {
                let id = uuid::Uuid::parse_str(&id).ok()?;
                Some((instance, SessionId::from_uuid(id)))
            })
            .collect())
    }

    async fn attach(&mut self, id: SessionId) -> Result<(), String> {
        if self.envelope.as_ref().is_some_and(|envelope| envelope.session == id) {
            return Ok(());
        }
        let (target, _) = self
            .session_ids()?
            .into_iter()
            .find(|(_, held)| *held == id)
            .ok_or("that session is no longer available")?;
        let payload = chirograph::wire::encode(&wire::SessionsActionV1::on(id)).map_err(err)?;
        let sessions = self.sessions.as_ref().ok_or("refresh the domain first")?;
        let mut intent = invocation(sessions, wire::ATTACH_SESSION_INTENT, payload);
        intent.target = target;
        accepted(self.door.invoke(intent).await?)?;
        self.refresh().await
    }

    pub async fn edit<T>(
        &mut self,
        title: &str,
        change: impl FnOnce(&mut Graph) -> Result<T, String>,
    ) -> Result<T, String> {
        self.refresh().await?;
        if self.envelope.is_none() {
            let sessions = self.sessions.as_ref().ok_or("no sessions")?;
            let mint = wire::SessionsActionV1::mint(Some(title.into()));
            let payload = chirograph::wire::encode(&mint).map_err(err)?;
            let intent = invocation(sessions, wire::MINT_SESSION_INTENT, payload);
            accepted(self.door.invoke(intent).await?)?;
            self.refresh().await?;
        }
        self.apply(wire::APPLY_EDITS_INTENT, change).await
    }

    pub async fn resolve<T>(
        &mut self,
        change: impl FnOnce(&mut Graph) -> Result<T, String>,
    ) -> Result<T, String> {
        self.apply(wire::RESOLVE_HEADS_INTENT, change).await
    }

    async fn apply<T>(
        &mut self,
        intent: &str,
        change: impl FnOnce(&mut Graph) -> Result<T, String>,
    ) -> Result<T, String> {
        let envelope = self.envelope.clone().ok_or("no session is attached")?;
        if envelope.read_only {
            return Err(format!(
                "attach a writable {} session before editing",
                self.domain
            ));
        }
        let revision = envelope.revision;
        let mut graph = envelope.into_graph()?;
        let edits = Arc::new(Mutex::new(Vec::new()));
        let captured = edits.clone();
        graph.set_recorder(Some(Arc::new(move |delta| {
            captured
                .lock()
                .expect("candidate edits")
                .push(delta.clone())
        })));
        let value = change(&mut graph)?;
        let steps = std::mem::take(&mut *edits.lock().map_err(err)?);
        if !steps.is_empty() || intent == wire::RESOLVE_HEADS_INTENT {
            let projection = self.projection.as_ref().ok_or("no graph projection")?;
            let payload = chirograph::wire::encode(&wire::ApplyEditsV1::checked(revision, steps))
                .map_err(err)?;
            let invocation = invocation(projection, intent, payload);
            accepted(self.door.invoke(invocation).await?)?;
            self.refresh().await?;
        }
        Ok(value)
    }

    async fn media(&mut self, call: &domain_media::MediaCall) -> Result<(), String> {
        let projection = self.named(domain_media::MERE_MEDIA).await?;
        let payload = chirograph::wire::encode(call).map_err(err)?;
        let intent = invocation(&projection, domain_media::MEDIA_INTENT, payload);
        accepted(self.door.invoke(intent).await?)
    }

    pub async fn store_body(&mut self, bytes: &[u8]) -> Result<MereBlobRef, String> {
        let digest = *blake3::hash(bytes).as_bytes();
        let begin = domain_media::MediaCall::Begin {
            bytes: bytes.len() as u64,
            digest,
        };
        self.media(&begin).await?;
        for (n, part) in bytes.chunks(MAX_PART_BYTES).enumerate() {
            let offset = (n * MAX_PART_BYTES) as u64;
            let bytes = part.to_vec();
            self.media(&domain_media::MediaCall::Part { offset, bytes })
                .await?;
        }
        self.media(&domain_media::MediaCall::Finish).await?;
        let projection = self.named(domain_media::MERE_MEDIA).await?;
        let (instance, _) = *sources(&projection, wire::SESSIONS_SOURCE)
            .first()
            .ok_or("the resident returned no stored body")?;
        let card = self.card(&projection, instance).await?;
        let staged = *card
            .media
            .first()
            .ok_or("the resident returned no stored body")?;
        let reference: MereBlobRef =
            serde_json::from_slice(&self.resource(&projection, staged).await?).map_err(err)?;
        if reference.content != digest {
            return Err("the resident stored another body".into());
        }
        Ok(reference)
    }

    pub async fn read_body(&mut self, reference: &MereBlobRef) -> Result<Vec<u8>, String> {
        let reference = reference.clone();
        let content = ContentHash(reference.content);
        self.media(&domain_media::MediaCall::Open { reference })
            .await?;
        let projection = self.named(domain_media::MERE_MEDIA).await?;
        self.resource(&projection, content).await
    }
}

fn sources(projection: &ProjectionSnapshot, adapter: &str) -> Vec<(sceno::InstanceId, String)> {
    let scene = &projection.scene;
    scene
        .active_items_in_order()
        .into_iter()
        .filter_map(|(instance, item)| {
            let source = scene.tables.sources.get(item.source.0 as usize)?.as_ref()?;
            (source.adapter == adapter).then(|| (instance, source.id.clone()))
        })
        .collect()
}

fn invocation(projection: &ProjectionSnapshot, intent: &str, payload: Vec<u8>) -> IntentInvocation {
    IntentInvocation {
        session: projection.session.clone(),
        target: sceno::InstanceId(0),
        observed_epoch: projection.scene.epoch,
        observed_revision: projection.scene.revision,
        intent: intent.into(),
        payload,
    }
}

fn accepted(result: IntentResult) -> Result<(), String> {
    match result {
        IntentResult::Accepted => Ok(()),
        IntentResult::Stale { .. } => Err(MOVED.into()),
        other => Err(format!("the resident refused: {other:?}")),
    }
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
