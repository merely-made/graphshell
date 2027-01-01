use catchment::MereBlobRef;
use chirograph::{
    CarrierRequestBody, CarrierResponseBody, ContentHash, IntentInvocation, IntentResult,
    ProjectionRequest, ProjectionSnapshot, ResourceRequest,
};
use graphshell_door::blob_door::MAX_PART_BYTES;
pub use graphshell_door::domain_door::{ensure_domain, ensure_domain_for};
use graphshell_door::projection::AppBrokerClient;
use kernel::graph::{CapturedDelta, Graph};
use mere_overmap::wire::graph_change::HOLD_INTENT;
use mere_overmap::wire::{self, domain_media};
use ostiary::app_admission::{AppId, AppRouteId};
use ostiary::declaration::AppDeclaration;
use pandect::SessionId;
use personae::PersonaId;
use std::collections::{BTreeMap, BTreeSet};
use std::future::Future;
use std::sync::{Arc, Mutex};

mod batches;
mod held;
mod lines;
mod saves;
pub use batches::Check;
pub(crate) use batches::split;
use held::{Held, Stood};
use lines::Entry;
pub use lines::{Head, Line, Seen, Session, Versions, combine};
use saves::{Over, TRIES};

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

pub struct DomainClient<D> {
    door: D,
    domain: String,
    application: String,
    sessions: Option<ProjectionSnapshot>,
    projection: Option<ProjectionSnapshot>,
    envelope: Option<Stood>,
    held: Held,
    check: Option<Check>,
    read: Option<Seen>,
}

impl DomainClient<AppBrokerClient> {
    pub async fn open(
        endpoint: &str,
        app: AppId,
        declaration: AppDeclaration,
        domain: &str,
    ) -> Result<Self, String> {
        let route = AppRouteId::new(crate::resident_mere::mere_route_id(domain)).map_err(err)?;
        Self::on_route(endpoint, app, declaration, domain, route).await
    }

    /// The personal domain keeps its original route. A selected partition
    /// uses the store UUID, not the home UUID, as its final path component.
    ///
    /// # Errors
    /// Reject invalid domain names, home IDs or route keys.
    pub fn route_in(
        domain: &str,
        persona: PersonaId,
        home: catchment::HomeId,
    ) -> Result<AppRouteId, String> {
        let domain = catchment::DomainId::new(domain).map_err(err)?;
        if home.0.is_nil() {
            return Err("missing home identity".into());
        }
        let mut route = crate::resident_mere::mere_route_id(domain.as_str());
        if home != catchment::HomeId::personal(persona) {
            route.push('/');
            route.push_str(&home.partition(persona, &domain).to_string());
        }
        AppRouteId::new(route).map_err(err)
    }

    /// Open or enroll exactly the selected home. The app's declaration
    /// must already allow the resolved route, before any ensure request.
    ///
    /// # Errors
    /// Reject a different persona, undeclared or inaccessible home, or a failed open.
    pub async fn open_in(
        endpoint: &str,
        app: AppId,
        declaration: AppDeclaration,
        domain: &str,
        persona: PersonaId,
        home: catchment::HomeId,
    ) -> Result<Self, String> {
        let route = Self::route_in(domain, persona, home)?;
        if !declaration.declares_route(&route) {
            return Err("the selected domain route is not declared by this application".into());
        }
        let expected = persona.as_uuid().to_string();
        let selected = home.0.to_string();
        ensure_domain_for(
            endpoint,
            &app,
            &declaration,
            domain,
            Some(&expected),
            Some(&selected),
        )
        .await?;
        Self::on_route(endpoint, app, declaration, domain, route).await
    }

    async fn on_route(
        endpoint: &str,
        app: AppId,
        declaration: AppDeclaration,
        domain: &str,
        route: AppRouteId,
    ) -> Result<Self, String> {
        let application = app.as_str().to_string();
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
            held: Held::default(),
            check: None,
            read: None,
        }
    }

    pub fn checked_by(mut self, check: Check) -> Self {
        self.check = Some(check);
        self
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
        for _ in 0..TRIES {
            if self.look().await? {
                return Ok(());
            }
        }
        Err(MOVED.into())
    }

    /// False when an edit arrived between reading the sessions and reading the attached one.
    async fn look(&mut self) -> Result<bool, String> {
        (self.envelope, self.projection, self.sessions) = (None, None, None);
        self.read = None;
        let sessions = self.named(wire::MERE_SESSIONS).await?;
        let projection = self.named(wire::MERE_GRAPH).await?;
        if let Some((instance, session)) = sources(&projection, wire::SESSION_ITEM_SOURCE)
            .into_iter()
            .next()
        {
            let card = self.card(&projection, instance).await?;
            let named = card
                .values
                .iter()
                .any(|value| value.label == wire::HEAD_LABEL);
            if named && sessions.scene.revision != projection.scene.revision {
                return Ok(false);
            }
            let material = *card.media.first().ok_or("missing session material")?;
            let bytes = self.resource(&projection, material).await?;
            let stood = self.held.read(&card, &bytes)?;
            if stood.at != (projection.scene.epoch, projection.scene.revision)
                || stood.application != self.application
                || stood.session.as_uuid().to_string() != session
            {
                return Err(format!(
                    "{} graph belongs to another application/session/revision",
                    self.domain
                ));
            }
            self.hold(&projection, &stood).await?;
            self.envelope = Some(stood);
        }
        self.sessions = Some(sessions);
        self.projection = Some(projection);
        Ok(true)
    }

    pub fn graph(&self) -> Result<Graph, String> {
        let stood = self.envelope.as_ref();
        Ok(stood.map_or_else(Graph::default, |stood| (*stood.graph).clone()))
    }

    async fn hold(&mut self, projection: &ProjectionSnapshot, stood: &Stood) -> Result<(), String> {
        let offers = projection.presentation.offers.values().flatten();
        let mut actions = offers.flat_map(|offer| &offer.semantics.actions);
        if !actions.any(|action| action.intent.0 == HOLD_INTENT) {
            return Ok(());
        }
        let Some((next, hold)) = self.held.with(stood) else {
            return Ok(());
        };
        let payload = chirograph::wire::encode(&hold).map_err(err)?;
        let intent = invocation(projection, HOLD_INTENT, payload);
        if self.door.invoke(intent).await? == IntentResult::Accepted {
            self.held = next;
        }
        Ok(())
    }

    pub fn concurrent(&self) -> bool {
        self.projection.as_ref().is_some_and(|projection| {
            let offers = projection.presentation.offers.values().flatten();
            let mut actions = offers.flat_map(|offer| &offer.semantics.actions);
            actions.any(|action| action.intent.0 == wire::RESOLVE_HEADS_INTENT)
        })
    }

    pub async fn heads(&mut self) -> Result<BTreeMap<SessionId, Graph>, String> {
        for _ in 0..TRIES {
            self.refresh().await?;
            let before = self.revision();
            match self.read_heads().await {
                Ok(graphs) if self.revision() == before => return Ok(graphs),
                Err(reason) if reason != MOVED => return Err(reason),
                _ => {},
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
        for _ in 0..TRIES {
            if self
                .envelope
                .as_ref()
                .is_some_and(|envelope| envelope.session == id)
            {
                return Ok(());
            }
            let ids = self.session_ids()?;
            let (target, _) = ids.into_iter().find(|(_, held)| *held == id).ok_or(MOVED)?;
            let payload = chirograph::wire::encode(&wire::SessionsActionV1::on(id)).map_err(err)?;
            let sessions = self.sessions.as_ref().ok_or("refresh the domain first")?;
            let mut intent = invocation(sessions, wire::ATTACH_SESSION_INTENT, payload);
            intent.target = target;
            let result = self.door.invoke(intent).await?;
            if !matches!(result, IntentResult::Stale { .. }) {
                accepted(result)?;
            }
            self.refresh().await?;
        }
        Err(MOVED.into())
    }

    pub async fn edit<T>(
        &mut self,
        title: &str,
        change: impl FnOnce(&mut Graph) -> Result<T, String>,
    ) -> Result<T, String> {
        self.refresh().await?;
        if self.envelope.is_none() {
            self.mint(title).await?;
        }
        self.apply(Over::Version, change).await
    }

    async fn mint(&mut self, title: &str) -> Result<(), String> {
        for _ in 0..TRIES {
            let sessions = self.sessions.as_ref().ok_or("no sessions")?;
            let mint = wire::SessionsActionV1::mint(Some(title.into()));
            let payload = chirograph::wire::encode(&mint).map_err(err)?;
            let intent = invocation(sessions, wire::MINT_SESSION_INTENT, payload);
            let result = self.door.invoke(intent).await?;
            self.refresh().await?;
            if !matches!(result, IntentResult::Stale { .. }) {
                return accepted(result);
            }
        }
        Err(MOVED.into())
    }

    pub async fn resolve<T>(
        &mut self,
        change: impl FnOnce(&mut Graph) -> Result<T, String>,
    ) -> Result<T, String> {
        let over = Over::Versions(self.versions().await?);
        self.apply(over, change).await
    }

    async fn apply<T>(
        &mut self,
        over: Over,
        change: impl FnOnce(&mut Graph) -> Result<T, String>,
    ) -> Result<T, String> {
        let envelope = self.envelope.clone().ok_or("no session is attached")?;
        if envelope.read_only {
            return Err(format!(
                "attach a writable {} session before editing",
                self.domain
            ));
        }
        let base = envelope.graph;
        let mut graph = (*base).clone();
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
        if !steps.is_empty() || matches!(over, Over::Versions(_)) {
            self.submit(over, &base, steps).await?;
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

#[cfg(test)]
mod selected_home {
    use super::*;
    use catchment::{DomainId, HomeId, MereRecord};
    use ostiary::declaration::NamePattern;
    use uuid::Uuid;
    type Client = DomainClient<AppBrokerClient>;

    #[test]
    fn selected_routes_match_catalog_records_and_keep_the_logical_domain() {
        let persona = PersonaId::new();
        let personal = HomeId::personal(persona);
        let named = HomeId(Uuid::from_u128(42));
        for home in [personal, named] {
            let domain = DomainId::new("notes").unwrap();
            let record = MereRecord {
                schema: catchment::MERE_RECORD_SCHEMA.into(),
                id: home.partition(persona, &domain),
                persona,
                domain,
                created_at_ms: 0,
                vault: None,
            };
            let route = Client::route_in("notes", persona, home).unwrap();
            assert_eq!(route.as_str(), format!("mere/{}", record.route_key()));
            assert_eq!(route.as_str() == "mere/notes", home == personal);
        }
        assert!(Client::route_in("notes/elsewhere", persona, named).is_err());
        assert!(Client::route_in("notes", persona, HomeId(Uuid::nil())).is_err());
    }

    #[tokio::test]
    async fn undeclared_selected_route_is_refused_before_contact_or_enrollment() {
        let declaration = AppDeclaration {
            routes: vec![
                NamePattern::exact("reservoir"),
                NamePattern::exact("mere/notes"),
            ],
            ..Default::default()
        };
        let error = Client::open_in(
            "offline",
            AppId::new("test"),
            declaration,
            "notes",
            PersonaId::new(),
            HomeId(Uuid::from_u128(42)),
        )
        .await
        .err()
        .unwrap();
        assert!(error.contains("not declared"));
    }
}
