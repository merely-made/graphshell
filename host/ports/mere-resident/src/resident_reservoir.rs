use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chirograph::{
    AdvertisedAction, BoundsRelationship, CachePolicy, CardValueV1, ContentHash,
    EndpointDescriptor, IntentEffect, IntentInvocation, IntentReference, IntentResult,
    PortableCardV1, PresentationBinding, PresentationCapability, PresentationCodec,
    PresentationKey, PresentationManifest, PresentationOffer, PresentationSemantics,
    ProjectionOffer, ProjectionRequest, ProjectionSession, ProjectionSnapshot, ProtocolVersion,
    ResourceRequest, ResourceResponse, SemanticRole,
};
use ostiary::app_admission::AppId;
use ostiary::route::ResidentEndpointRoute;
use graphshell_endpoint::{IntentSink, PresentationSource, ProjectionCatalog, ProjectionSource};
use graphshell_host::endpoint_catalog::{ResidentEndpointCatalog, ResidentEndpointCatalogError};
use muniment::RedbBackend;
use pandect::{
    Author, DomainId, MereApplicationAccess, MereId, MereRecord, ReservoirStore,
};
use personae::PersonaId;
use sceno::{
    Arrangement, Footprint, InstanceId, ProjectedItem, Representation, Scene, Score, Size2,
    SourceRef, Transform2,
};
use scenotime::{Revision, SceneEpoch, SceneSnapshot};
use serde::{Deserialize, Serialize};

use dramatis_resident::custody_host::{PersonaIndex, resolve_persona};
use crate::reservoir_custody::{Protected, ReservoirCustody};
use crate::resident_mere::MereRoutes;
use crate::settings::ReservoirLaneSettings;

pub const RESIDENT_RESERVOIR_ROUTE: &str = "reservoir";
pub fn mere_client_declaration() -> ostiary::declaration::AppDeclaration {
    use ostiary::declaration::NamePattern;
    ostiary::declaration::AppDeclaration {
        routes: vec![
            NamePattern::exact(RESIDENT_RESERVOIR_ROUTE),
            NamePattern::exact(ostiary::app_admission::AppRouteId::identity().as_str()),
            NamePattern::prefix("mere/"),
            NamePattern::prefix("ambient/mere/"),
        ],
        ..Default::default()
    }
}

pub const RESIDENT_RESERVOIR_NOTICE_POLL: Duration = Duration::from_millis(50);
pub const RESERVOIR_ENSURE_MERE_INTENT: &str = "mere.reservoir.ensure";
pub const ENSURE_MERE_SCHEMA: &str = "mere.reservoir.ensure/v1";
const SESSION: &str = "djinn.reservoir/v1";
const SOURCE_KIND: &str = "mere.reservoir";
const EPOCH: SceneEpoch = SceneEpoch(1);
const RESERVOIR_INSTANCE: InstanceId = InstanceId(0);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnsureMereV1 {
    pub schema: String,
    pub domain: String,
}

impl EnsureMereV1 {
    pub fn new(domain: impl Into<String>) -> Self {
        Self {
            schema: ENSURE_MERE_SCHEMA.to_string(),
            domain: domain.into(),
        }
    }
}

pub enum ReservoirLane {
    Off,
    Unavailable(String),
    Open(ResidentReservoir),
}

impl ReservoirLane {
    pub async fn open(
        shared_root: &Path,
        settings: &ReservoirLaneSettings,
        personas: Arc<dyn PersonaIndex>,
        keys: impl FnOnce(PersonaId) -> ReservoirCustody,
    ) -> Self {
        if !settings.enabled {
            return Self::Off;
        }
        let persona = match resolve_persona(personas, settings.persona).await {
            Ok(persona) => persona,
            Err(reason) => return Self::Unavailable(reason),
        };
        let keys = keys(persona);
        if keys.persona != persona {
            return Self::Unavailable("custody belongs to another reservoir persona".into());
        }
        match ResidentReservoir::open(shared_root, keys).await {
            Ok(reservoir) => Self::Open(reservoir),
            Err(reason) => Self::Unavailable(reason),
        }
    }

    pub fn reservoir(&self) -> Option<&ResidentReservoir> {
        match self {
            Self::Open(reservoir) => Some(reservoir),
            Self::Off | Self::Unavailable(_) => None,
        }
    }

    pub async fn close(self) -> Result<(), String> {
        match self {
            Self::Open(reservoir) => Arc::try_unwrap(reservoir.shared)
                .map(drop)
                .map_err(|_| "reservoir route still has active borrowers".to_string()),
            Self::Off | Self::Unavailable(_) => Ok(()),
        }
    }
}

struct Shared {
    persona: PersonaId,
    keys: ReservoirCustody,
    gate: Arc<dyn catchment::StoreCustody>,
    store: tokio::sync::Mutex<ReservoirStore<Protected<RedbBackend>>>,
    revision: AtomicU64,
}

impl Shared {
    async fn store(
        &self,
    ) -> Result<tokio::sync::MutexGuard<'_, ReservoirStore<Protected<RedbBackend>>>, String> {
        let store = self.store.lock().await;
        self.gate.writable()?;
        Ok(store)
    }
}

pub struct ResidentReservoir {
    shared: Arc<Shared>,
}

impl ResidentReservoir {
    pub async fn open(shared_root: &Path, keys: ReservoirCustody) -> Result<Self, String> {
        let persona = keys.persona;
        let gate = keys.index().gate;
        let backend = keys.open_index(shared_root).await?;
        let store = ReservoirStore::open(backend, persona).await.map_err(|error| error.to_string())?;
        Ok(Self {
            shared: Arc::new(Shared {
                persona,
                keys,
                gate,
                store: tokio::sync::Mutex::new(store),
                revision: AtomicU64::new(1),
            }),
        })
    }

    #[cfg(any(test, feature = "test-fixtures"))]
    #[doc(hidden)]
    pub async fn open_fixture(shared_root: &Path, persona: PersonaId) -> Result<Self, String> {
        Self::open(shared_root, ReservoirCustody::fixture(persona)).await
    }

    pub(crate) fn custody(&self) -> &ReservoirCustody {
        &self.shared.keys
    }

    pub fn persona(&self) -> PersonaId {
        self.shared.persona
    }

    pub fn weak_reader(&self) -> impl Fn() -> Option<Self> + Send + Sync + use<> {
        let shared = Arc::downgrade(&self.shared);
        move || shared.upgrade().map(|shared| Self { shared })
    }

    pub async fn meres(&self) -> Result<Vec<MereRecord>, String> {
        Ok(self.shared.store().await?.meres().cloned().collect())
    }

    pub async fn access_decisions(&self) -> Result<Vec<(MereId, AppId, MereApplicationAccess)>, String> {
        Ok(self.shared
            .store()
            .await?
            .access()
            .map(|(mere, app, access)| (mere, AppId::new(app), access.clone()))
            .collect())
    }

    pub(crate) async fn record_access(
        &self,
        mere: MereId,
        app: AppId,
        denied: bool,
        ambient: bool,
        via: AppId,
    ) -> Result<(), String> {
        self.shared.store().await?
            .set_application_access(
                mere,
                app.to_string(),
                MereApplicationAccess {
                    denied,
                    ambient,
                    recorded_at_ms: SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|time| time.as_millis() as u64)
                        .unwrap_or_default(),
                    author: Author::person(self.persona().as_uuid().to_string())
                        .via(via.to_string()),
                },
            )
            .await
            .map_err(|error| error.to_string())?;
        self.shared.revision.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    pub fn register(
        &self,
        catalog: &mut ResidentEndpointCatalog,
        routes: Option<MereRoutes>,
    ) -> Result<(), ResidentEndpointCatalogError> {
        if let Some(routes) = &routes {
            tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current().block_on(routes.load_access(self))
            })
            .map_err(|reason| ResidentEndpointCatalogError::Open {
                id: RESIDENT_RESERVOIR_ROUTE.into(),
                reason,
            })?;
        }
        let shared = Arc::clone(&self.shared);
        catalog.register(RESIDENT_RESERVOIR_ROUTE, "Reservoir", move |context| {
            Ok(ReservoirEndpoint {
                shared: Arc::clone(&shared),
                routes: routes.clone(),
                application: context.application().map(AppId::new),
            })
        })
    }

    pub fn route() -> ResidentEndpointRoute {
        ResidentEndpointRoute::new(RESIDENT_RESERVOIR_ROUTE, RESIDENT_RESERVOIR_NOTICE_POLL)
            .expect("the resident reservoir route is valid")
    }
}

struct ReservoirEndpoint {
    shared: Arc<Shared>,
    routes: Option<MereRoutes>,
    application: Option<AppId>,
}

struct ServedCard {
    source: String,
    label: String,
    bytes: Vec<u8>,
    actions: Vec<AdvertisedAction>,
}

impl ReservoirEndpoint {
    fn session() -> ProjectionSession {
        ProjectionSession(SESSION.into())
    }

    fn request() -> ProjectionRequest {
        ProjectionRequest {
            version: ProtocolVersion::V1,
            session: Self::session(),
            score: Score::new(Arrangement::Spiral(Default::default())),
        }
    }

    fn revision(&self) -> Revision {
        Revision(self.shared.revision.load(Ordering::SeqCst))
    }

    fn run<T>(&self, operation: impl std::future::Future<Output = T>) -> T {
        tokio::task::block_in_place(|| tokio::runtime::Handle::current().block_on(operation))
    }

    fn ensure_action() -> AdvertisedAction {
        AdvertisedAction {
            intent: IntentReference(RESERVOIR_ENSURE_MERE_INTENT.into()),
            label: "Ensure a mere".into(),
            explanation: "Open the mere for a data domain, creating it if this persona has none. \
                          A domain has exactly one mere."
                .into(),
            payload_schema: ENSURE_MERE_SCHEMA.into(),
            input_form: None,
            effect: IntentEffect::DomainTruth,
            icon: None,
        }
    }

    fn cards(&self) -> Result<Vec<ServedCard>, String> {
        let meres = self.run(async {
            let store = self.shared.store().await?;
            Ok::<_, String>(store
                .meres()
                .filter(|mere| {
                    self.application.as_ref().is_none_or(|app| {
                        !store
                            .application_access(mere.id, app.as_str())
                            .is_some_and(|access| access.denied)
                    })
                })
                .cloned()
                .collect::<Vec<_>>())
        })?;
        let mut cards = Vec::with_capacity(meres.len() + 1);
        let reservoir = PortableCardV1 {
            title: "Reservoir".into(),
            values: vec![
                CardValueV1 {
                    label: "Persona".into(),
                    value: self.shared.persona.as_uuid().to_string(),
                },
                CardValueV1 {
                    label: "Meres".into(),
                    value: meres.len().to_string(),
                },
            ],
            badges: Vec::new(),
            media: Vec::new(),
        };
        cards.push(ServedCard {
            source: "reservoir".into(),
            label: "Reservoir".into(),
            bytes: serde_json::to_vec(&reservoir).map_err(|error| error.to_string())?,
            actions: vec![Self::ensure_action()],
        });
        for mere in meres {
            let card = PortableCardV1 {
                title: mere.domain.to_string(),
                values: vec![
                    CardValueV1 {
                        label: "Mere".into(),
                        value: mere.id.to_string(),
                    },
                    CardValueV1 {
                        label: "Created (ms)".into(),
                        value: mere.created_at_ms.to_string(),
                    },
                ],
                badges: Vec::new(),
                media: Vec::new(),
            };
            cards.push(ServedCard {
                source: mere.id.to_string(),
                label: format!("Mere: {}", mere.domain),
                bytes: serde_json::to_vec(&card).map_err(|error| error.to_string())?,
                actions: Vec::new(),
            });
        }
        Ok(cards)
    }

    fn check_intent(&self, intent: &IntentInvocation) -> Result<(), IntentResult> {
        if intent.session != Self::session() || intent.target != RESERVOIR_INSTANCE {
            return Err(IntentResult::Rejected {
                reason: "intent names another reservoir session or target".into(),
            });
        }
        let current = self.revision();
        if intent.observed_epoch != EPOCH || intent.observed_revision != current {
            return Err(IntentResult::stale(EPOCH, current));
        }
        Ok(())
    }
}

impl ProjectionCatalog for ReservoirEndpoint {
    fn describe(&self) -> EndpointDescriptor {
        EndpointDescriptor {
            label: "Djinn reservoir".into(),
            projections: vec![ProjectionOffer {
                label: "This persona's meres".into(),
                request: Self::request(),
            }],
        }
    }
}

impl ProjectionSource for ReservoirEndpoint {
    type Error = String;

    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, Self::Error> {
        if request.session != Self::session() {
            return Err("reservoir snapshot names another session".into());
        }
        let revision = self.revision();
        let cards = self.cards()?;
        let mut scene = Scene::new();
        let mut presentation = PresentationManifest::default();
        for (index, card) in cards.iter().enumerate() {
            let source = scene.intern_source(SourceRef::new(SOURCE_KIND, &card.source));
            scene.items.push(ProjectedItem {
                source,
                space: Scene::WORLD,
                transform: Transform2::IDENTITY,
                footprint: Footprint::Rect {
                    size: Size2::new(1.0, 1.0),
                },
                representation: Representation::Card,
                layer: 0,
                visible: true,
                hit: None,
                channels: Vec::new(),
            });
            let key = PresentationKey(card.source.clone());
            presentation.bindings.push(PresentationBinding {
                instance: InstanceId(index as u32),
                key: key.clone(),
            });
            presentation.offers.insert(
                key,
                vec![PresentationOffer {
                    codec: PresentationCodec::PortableCardV1,
                    resource: ContentHash::of(&card.bytes),
                    byte_size: card.bytes.len() as u64,
                    requires: PresentationCapability::PortableCard,
                    semantics: PresentationSemantics {
                        label: card.label.clone(),
                        role: SemanticRole::Graphic,
                        bounds: BoundsRelationship::FitWithinFootprint,
                        actions: card.actions.clone(),
                    },
                }],
            );
        }
        Ok(ProjectionSnapshot {
            version: ProtocolVersion::V1,
            session: Self::session(),
            scene: SceneSnapshot::from_dense(EPOCH, revision, scene)
                .map_err(|error| format!("{error:?}"))?,
            presentation,
            cache_policy: CachePolicy::default(),
        })
    }
}

impl PresentationSource for ReservoirEndpoint {
    type Error = String;

    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, Self::Error> {
        if request.session != Self::session() {
            return Err("reservoir resource names another session".into());
        }
        let bytes = self
            .cards()?
            .into_iter()
            .find(|card| ContentHash::of(&card.bytes) == request.resource)
            .map(|card| card.bytes)
            .ok_or("reservoir resource is no longer current; request a new snapshot")?;
        Ok(ResourceResponse {
            session: Self::session(),
            resource: request.resource,
            bytes,
        })
    }
}

impl IntentSink for ReservoirEndpoint {
    type Error = String;

    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, Self::Error> {
        self.shared.gate.writable()?;
        if let Err(result) = self.check_intent(&intent) {
            return Ok(result);
        }
        match intent.intent.as_str() {
            RESERVOIR_ENSURE_MERE_INTENT => {
                let ensure: EnsureMereV1 = match chirograph::wire::decode(&intent.payload) {
                    Ok(ensure) => ensure,
                    Err(error) => {
                        return Ok(IntentResult::Rejected {
                            reason: format!("invalid ensure-mere payload: {error}"),
                        });
                    },
                };
                if ensure.schema != ENSURE_MERE_SCHEMA {
                    return Ok(IntentResult::Rejected {
                        reason: format!("unknown ensure-mere schema {:?}", ensure.schema),
                    });
                }
                let domain = match DomainId::new(ensure.domain) {
                    Ok(domain) => domain,
                    Err(error) => {
                        return Ok(IntentResult::Rejected {
                            reason: error.to_string(),
                        });
                    },
                };
                let denied = self.run(async {
                    let store = self.shared.store().await?;
                    Ok::<_, String>(store.get(&domain).is_some_and(|mere| {
                        self.application.as_ref().is_some_and(|app| {
                            store
                                .application_access(mere.id, app.as_str())
                                .is_some_and(|access| access.denied)
                        })
                    }))
                })?;
                if denied {
                    return Ok(IntentResult::Rejected {
                        reason: "this application is explicitly denied the mere".into(),
                    });
                }
                let created_at_ms = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_millis() as u64)
                    .unwrap_or_default();
                let vault = match &self.routes {
                    Some(routes) => routes.check_enrollment(domain.as_str())?,
                    None => None,
                };
                let result = self.run(async {
                    self.shared.store().await?
                        .ensure_with_vault(domain, created_at_ms, vault)
                        .await.map_err(|error| error.to_string())
                });
                match result {
                    Ok((mere, created)) => {
                        if created {
                            self.shared.revision.fetch_add(1, Ordering::SeqCst);
                        }
                        if let Some(routes) = &self.routes
                            && let Err(error) = self.run(routes.serve(&mere))
                        {
                            return Ok(IntentResult::Rejected {
                                reason: format!(
                                    "the mere is kept but its route did not open: {error}"
                                ),
                            });
                        }
                        Ok(IntentResult::Accepted)
                    },
                    Err(error) => Ok(IntentResult::Rejected {
                        reason: error.to_string(),
                    }),
                }
            },
            other => Ok(IntentResult::Rejected {
                reason: format!("the reservoir has no intent {other:?}"),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use graphshell_host::lifecycle::AdmittedEndpointContext;
    use uuid::Uuid;

    fn persona(n: u128) -> PersonaId {
        PersonaId::from_uuid(Uuid::from_u128(n))
    }

    fn ensure(snapshot: &ProjectionSnapshot, domain: &str) -> IntentInvocation {
        IntentInvocation {
            session: ReservoirEndpoint::session(),
            target: RESERVOIR_INSTANCE,
            observed_epoch: snapshot.scene.epoch,
            observed_revision: snapshot.scene.revision,
            intent: RESERVOIR_ENSURE_MERE_INTENT.into(),
            payload: chirograph::wire::encode(&EnsureMereV1::new(domain)).unwrap(),
        }
    }

    #[tokio::test]
    async fn opening_a_plain_catalog_preserves_its_records() {
        use muniment::Backend;
        let root = tempfile::tempdir().unwrap();
        let person = persona(11);
        let raw = catchment::open_reservoir_backend(root.path(), person).unwrap();
        let mut old = ReservoirStore::open(raw.clone(), person).await.unwrap();
        old.ensure(DomainId::new("music").unwrap(), 42).await.unwrap();
        let previous = raw.get(catchment::RESERVOIR_INDEX_SLOT).await.unwrap().unwrap();
        drop((old, raw));
        let keys = ReservoirCustody::fixture(person);
        let migrated = ResidentReservoir::open(root.path(), keys.clone()).await.unwrap();
        assert_eq!(migrated.meres().await.unwrap()[0].created_at_ms, 42);
        drop(migrated);
        let sealed = keys.open_index(root.path()).await.unwrap();
        assert_eq!(sealed.get(catchment::RESERVOIR_INDEX_SLOT).await.unwrap(), Some(previous));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn live_custody_protects_disk_stores_and_a_previously_open_catalog() {
        use crate::resident_mere::fixture::{VAULT_PASSPHRASE, retained_custody};
        use muniment::Backend;

        let tmp = tempfile::tempdir().unwrap();
        let (host, _) = retained_custody(tmp.path());
        let root = tmp.path().join("retained-custody");
        let persona = crate::resident_mere::fixture::retained_persona();
        let keys = ReservoirCustody::new(host.clone(), root.clone(), persona);
        let reservoir = ResidentReservoir::open(&root, keys.clone()).await.unwrap();
        let mut catalog = ResidentEndpointCatalog::new();
        reservoir.register(&mut catalog, None).unwrap();
        let context = AdmittedEndpointContext::new(ProjectionSession("fixture".into()), [9; 32]);
        let mut endpoint = catalog.open(RESIDENT_RESERVOIR_ROUTE, &context).unwrap();
        let request = ReservoirEndpoint::request();
        let before = endpoint.snapshot(request.clone()).unwrap();
        assert_eq!(endpoint.invoke(ensure(&before, "music")).unwrap(), IntentResult::Accepted);
        let record = reservoir.meres().await.unwrap().remove(0);
        let sessions = keys.open_sessions(&root, record.id).unwrap();
        let archive = keys.open_archive(&root, record.id).unwrap();
        sessions.put("saved", b"private session").await.unwrap();
        archive.put("saved", b"private archive").await.unwrap();

        host.lock_vault().unwrap();
        assert!(reservoir.meres().await.is_err());
        assert!(reservoir.access_decisions().await.is_err());
        assert!(endpoint.snapshot(request.clone()).is_err());
        assert!(endpoint.invoke(ensure(&before, "music")).is_err());
        assert!(sessions.get("saved").await.is_err());
        assert!(archive.delete("saved").await.is_err());
        host.unlock_vault(castellan::custody::UnlockMethod::Passphrase(VAULT_PASSPHRASE)).unwrap();
        assert!(endpoint.snapshot(request).is_ok());
        drop((endpoint, catalog, reservoir, sessions, archive));
        let raw_index = catchment::open_reservoir_backend(&root, persona).unwrap();
        let index = raw_index.get(catchment::RESERVOIR_INDEX_SLOT).await.unwrap().unwrap();
        assert!(serde_json::from_slice::<serde_json::Value>(&index).unwrap().get("ciphertext").is_some());
        drop(raw_index);
        let reopened = ResidentReservoir::open(&root, keys.clone()).await.unwrap();
        assert_eq!(reopened.meres().await.unwrap(), vec![record.clone()]);
        assert_eq!(keys.open_sessions(&root, record.id).unwrap().get("saved").await.unwrap().unwrap(), b"private session");
        assert_eq!(keys.open_archive(&root, record.id).unwrap().get("saved").await.unwrap().unwrap(), b"private archive");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_domain_vault_locks_its_open_route_and_survives_a_restart() {
        use crate::domain_registry::{Authority, DomainRegistration, DomainRegistry};
        use crate::door::app_broker::AppEndpointCatalog;
        use crate::resident_mere::fixture::{VAULT_PASSPHRASE, retained_custody};
        use djinn::door::app_admission::AllowedAppRoutes;
        use djinn::door::app_admission::AppRouteGrants;

        let temp = tempfile::tempdir().unwrap();
        let person = crate::resident_mere::fixture::retained_persona();
        let (host, _) = retained_custody(temp.path());
        let vault =
            ReservoirCustody::new(host.clone(), temp.path().join("retained-custody"), person);
        let id = vault.vault_id().unwrap();
        let registration = DomainRegistration::new(
            "music",
            AppId::new("woodshed"),
            "v1",
            Authority::graph(Arc::new(|_| Ok(()))),
        )
        .with_vault(id);
        let registry = DomainRegistry::new().register(registration).unwrap();
        let app_catalog = AppEndpointCatalog::new(ResidentEndpointCatalog::new());
        let grants = AppRouteGrants::new(AllowedAppRoutes::none());
        crate::applications::install(
            &grants,
            vec![crate::applications::grant_for(
                &AppId::new("woodshed"),
                &mere_client_declaration(),
                None,
            )],
        );
        let routes = || {
            MereRoutes::new(
                temp.path().into(),
                person,
                app_catalog.clone(),
                grants.clone(),
            )
        };
        let opted = routes()
            .with_registry(&registry)
            .unwrap()
            .with_domain_vault(id, vault)
            .unwrap();
        let reservoir = ResidentReservoir::open_fixture(temp.path(), person)
            .await
            .unwrap();
        let mut catalog = ResidentEndpointCatalog::new();
        reservoir
            .register(&mut catalog, Some(opted.clone()))
            .unwrap();
        let context = AdmittedEndpointContext::new(ProjectionSession("fixture".into()), [9; 32]);
        let mut endpoint = catalog.open(RESIDENT_RESERVOIR_ROUTE, &context).unwrap();
        let request = ReservoirEndpoint::request();
        let before = endpoint.snapshot(request.clone()).unwrap();
        host.lock_vault().unwrap();
        assert!(endpoint.invoke(ensure(&before, "music")).is_err());
        assert!(reservoir.meres().await.unwrap().is_empty());
        host.unlock_vault(castellan::custody::UnlockMethod::Passphrase(
            VAULT_PASSPHRASE,
        ))
        .unwrap();
        assert_eq!(
            endpoint.invoke(ensure(&before, "music")).unwrap(),
            IntentResult::Accepted
        );
        let record = reservoir.meres().await.unwrap().remove(0);
        assert_eq!(record.vault, Some(id));
        let app = crate::resident_mere::fixture::context("woodshed");
        let mut open = app_catalog
            .update(|routes| routes.open("mere/music", &app))
            .await
            .unwrap();
        let summary = open.describe().projections[0].request.clone();
        open.snapshot(summary.clone()).unwrap();
        host.lock_vault().unwrap();
        assert!(endpoint.snapshot(request).is_ok());
        assert!(open.snapshot(summary.clone()).is_err());
        assert!(opted.serve(&record).await.is_err());
        host.unlock_vault(castellan::custody::UnlockMethod::Passphrase(
            VAULT_PASSPHRASE,
        ))
        .unwrap();
        opted.serve(&record).await.unwrap();
        open.snapshot(summary).unwrap();
        drop((open, endpoint, catalog, opted, reservoir));
        let reopened = ResidentReservoir::open_fixture(temp.path(), person)
            .await
            .unwrap();
        let record = reopened.meres().await.unwrap().remove(0);
        let ordinary = routes();
        ordinary.load_access(&reopened).await.unwrap();
        assert!(ordinary.serve(&record).await.is_err());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_admitted_session_ensures_and_lists_meres_through_the_route() {
        let root = tempfile::tempdir().unwrap();
        let reservoir = ResidentReservoir::open_fixture(root.path(), persona(7))
            .await
            .unwrap();
        let mut catalog = ResidentEndpointCatalog::new();
        reservoir.register(&mut catalog, None).unwrap();
        let context = AdmittedEndpointContext::new(
            chirograph::ProjectionSession("v1:cleromancy".into()),
            [0xa7; 32],
        );
        let mut session = catalog.open(RESIDENT_RESERVOIR_ROUTE, &context).unwrap();
        let request = session.describe().projections.remove(0).request;

        let empty = session.snapshot(request.clone()).unwrap();
        assert_eq!(
            empty.presentation.bindings.len(),
            1,
            "only the reservoir card"
        );

        assert_eq!(
            session.invoke(ensure(&empty, "divination")).unwrap(),
            IntentResult::Accepted
        );
        let one = session.snapshot(request.clone()).unwrap();
        assert_eq!(one.presentation.bindings.len(), 2);
        assert_ne!(one.scene.revision, empty.scene.revision);

        assert_eq!(
            session.invoke(ensure(&one, "divination")).unwrap(),
            IntentResult::Accepted
        );
        let same = session.snapshot(request.clone()).unwrap();
        assert_eq!(same.scene.revision, one.scene.revision);

        let mut other = catalog.open(RESIDENT_RESERVOIR_ROUTE, &context).unwrap();
        let seen = other.snapshot(request).unwrap();
        assert_eq!(seen.presentation.bindings.len(), 2);

        let meres = reservoir.meres().await.unwrap();
        assert_eq!(meres.len(), 1);
        assert_eq!(meres[0].domain.as_str(), "divination");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_bad_domain_or_a_stale_revision_changes_nothing() {
        let root = tempfile::tempdir().unwrap();
        let reservoir = ResidentReservoir::open_fixture(root.path(), persona(8))
            .await
            .unwrap();
        let mut catalog = ResidentEndpointCatalog::new();
        reservoir.register(&mut catalog, None).unwrap();
        let context =
            AdmittedEndpointContext::new(chirograph::ProjectionSession("v1:test".into()), [1; 32]);
        let mut session = catalog.open(RESIDENT_RESERVOIR_ROUTE, &context).unwrap();
        let request = session.describe().projections.remove(0).request;
        let snapshot = session.snapshot(request).unwrap();

        assert!(matches!(
            session.invoke(ensure(&snapshot, "Not A Domain")).unwrap(),
            IntentResult::Rejected { .. }
        ));
        assert_eq!(
            session.invoke(ensure(&snapshot, "notes")).unwrap(),
            IntentResult::Accepted
        );
        assert!(matches!(
            session.invoke(ensure(&snapshot, "seeds")).unwrap(),
            IntentResult::Stale { .. }
        ));
        assert_eq!(reservoir.meres().await.unwrap().len(), 1);
    }

    struct Indexed(Vec<PersonaId>);

    impl PersonaIndex for Indexed {
        fn personas(&self) -> Result<Vec<PersonaId>, String> {
            Ok(self.0.clone())
        }
    }

    fn index(personas: &[u128]) -> Arc<dyn PersonaIndex> {
        Arc::new(Indexed(personas.iter().map(|n| persona(*n)).collect()))
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_lane_takes_the_sole_persona_custody_discloses_and_refuses_several() {
        let root = tempfile::tempdir().unwrap();
        match ReservoirLane::open(root.path(), &ReservoirLaneSettings::default(), index(&[5, 6]), ReservoirCustody::fixture).await {
            ReservoirLane::Unavailable(reason) => assert!(reason.contains("several personas") && reason.contains(&persona(6).as_uuid().to_string())),
            _ => panic!("two personas and none named must leave the lane unavailable"),
        }
        let lane = ReservoirLane::open(root.path(), &ReservoirLaneSettings::default(), index(&[5]), ReservoirCustody::fixture).await;
        assert_eq!(lane.reservoir().unwrap().persona(), persona(5));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_lane_reports_why_it_is_unavailable_and_refuses_a_second_owner() {
        let root = tempfile::tempdir().unwrap();
        match ReservoirLane::open(root.path(), &ReservoirLaneSettings::default(), index(&[]), ReservoirCustody::fixture).await {
            ReservoirLane::Unavailable(reason) => assert!(reason.contains("no persona wallet")),
            _ => panic!("a root with no persona wallet must leave the lane unavailable"),
        }
        let off = ReservoirLaneSettings {
            enabled: false,
            ..ReservoirLaneSettings::default()
        };
        assert!(matches!(
            ReservoirLane::open(root.path(), &off, index(&[]), ReservoirCustody::fixture).await,
            ReservoirLane::Off
        ));

        let named = ReservoirLaneSettings {
            persona: Some(persona(9)),
            ..ReservoirLaneSettings::default()
        };
        let first = ReservoirLane::open(root.path(), &named, index(&[]), ReservoirCustody::fixture).await;
        assert!(first.reservoir().is_some());
        match ReservoirLane::open(root.path(), &named, index(&[]), ReservoirCustody::fixture).await {
            ReservoirLane::Unavailable(reason) => {
                assert!(reason.contains("could not open the reservoir"))
            },
            _ => panic!("a second owner must be refused while the first holds the reservoir"),
        }
        drop(first);
        assert!(
            ReservoirLane::open(root.path(), &named, index(&[]), ReservoirCustody::fixture)
                .await
                .reservoir()
                .is_some()
        );
    }
}
