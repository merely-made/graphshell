use incipit_session::IncipitSessions;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::time::{Duration, SystemTime};

use crate::handlers::{
    HandlerOffer, HandlerRegistry, OpenAddressV1, handler_from_intent, intent_id,
};
use crate::session_item;
use crate::{GraphSession, MereSessions, Pending, Reverted};
use attention::decode_view;
use chirograph::{
    BoundsRelationship, CachePolicy, CardValueV1, ContentHash, EndpointDescriptor,
    IntentInvocation, IntentResult, PortableCardV1, PresentationBinding, PresentationCapability,
    PresentationCodec, PresentationKey, PresentationManifest, PresentationOffer,
    PresentationSemantics, ProjectionOffer, ProjectionRequest, ProjectionSession,
    ProjectionSnapshot, ProtocolVersion, ResourceRequest, ResourceResponse, SemanticRole,
};
use graphshell_endpoint::{IntentSink, PresentationSource, ProjectionCatalog, ProjectionSource};
pub use incipit::view::ViewIntent as SessionViewIntent;
use incipit::view::{VIEW_INTENT_SCHEMA, ViewIntent};
use kernel::graph::apply::{GraphDelta, apply_graph_delta};
use kernel::graph::{CapturedDelta, Graph, NodeFacetStore, NodeKey, RelationKey};
use kernel::persistence::GraphSnapshot;
use kernel::time::wall_clock_now;
use mere::model::author::Author;
use muniment::{Backend, JsonSlots, StoreError};
use pandect::graph_placement::{PlacementProfile, materialize_snapshot_with};
use pandect::graph_session::{CommitExtra, LegacyTransactionBackend};
use pandect::{SessionError, SessionId, ViewKey, ViewState};
use periplus::{FacetError, FacetId};
use sceno::{
    Arrangement, Footprint, InstanceId, LinkKey, LinkStratum, ProjectedItem, Rect, Representation,
    RoutedRelation, Scene, Score, Size2, SourceInterner, SourceRef, Transform2, Vec2,
};
use scenograph::SourceBinding;
use scenograph::link::{LinkSource, LinkSourceRevision};
use scenotime::{Revision, SceneEpoch, SceneSnapshot};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use incipit_session::access::{
    AccessContext, AccessError, AccessHistory, access_history, record_access,
};
use mere_overmap::wire;

const SESSION_ITEM_INSTANCE: InstanceId = InstanceId(0);

const SERVED_FOOTPRINT: (f32, f32) = (240.0, 112.0);
const SERVED_VIEWPORT: (u32, u32) = (1280, 720);
const SERVED_ZOOM: f32 = 1.0;

pub const HOST_SLOT: &str = "graphshell/mere-host/v1";
pub const EPOCH_SLOT: &str = "graphshell/projection-epoch/v1";
pub const GRAPHSHELL: &str = "graphshell";
pub const LOCAL_SESSION: &str = "local:mere";

pub const FIXTURE_WEB_ADDRESS: &str = "https://example.test/i2p-port";
pub const FIXTURE_NON_WEB_ADDRESS: &str = "i2p://reference/service";
pub const FIXTURE_FILE_ADDRESS: &str = "file:///Graphshell/reference-notes.md";
pub const FIXTURE_SCENE_ADDRESS: &str = "mere://scene/reference-host";
pub const FIXTURE_REMOTE_ADDRESS: &str = "graphshell://projection/loopback-g1";
pub const FIXTURE_PERSONA_ADDRESS: &str = "personae://persona/alice";
pub const FIXTURE_DEVICE_ONE_ADDRESS: &str = "personae://device/laptop";
pub const FIXTURE_DEVICE_TWO_ADDRESS: &str = "personae://device/phone";
pub const FIXTURE_KEY_ADDRESS: &str = "personae://key/ssh-ed25519/test";
pub const FIXTURE_GRANT_ADDRESS: &str = "personae://grant/open-addresses";
pub const FIXTURE_RECEIPT_ADDRESS: &str = "personae://receipt/signing/test";
pub const LINK_REST_A1_ADDRESS: &str = "https://link-rest.fixture/a/first";
pub const LINK_REST_A2_ADDRESS: &str = "https://link-rest.fixture/a/alias";
pub const LINK_REST_B1_ADDRESS: &str = "https://link-rest.fixture/b/first";
pub const LINK_REST_B2_ADDRESS: &str = "https://link-rest.fixture/b/alias";
pub const UNKNOWN_FIXTURE_FACET: &str = "future.graphshell.transport-route/v7";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectedPersonaRef {
    pub persona: String,
    pub profile: String,
}

#[derive(Debug)]
pub enum MereHostError {
    Store(StoreError),
    Session(SessionError),
    Access(AccessError),
    Facet(FacetError),
    InvalidSnapshot(String),
    WrongSession,
    MissingResource,
    OwnershipUnproven,
    Live(incipit_session::live_graph::LiveEditError),
    Settings(crate::resident_host::ResidentSettingsError),
    NotPinned,
    ResourceDigest(mere::formats::canon::SortedNQuadsError),
}

impl std::fmt::Display for MereHostError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store(error) => write!(formatter, "Mere host storage: {error}"),
            Self::Session(error) => write!(formatter, "Mere session: {error}"),
            Self::Access(error) => write!(formatter, "{error}"),
            Self::Facet(error) => write!(formatter, "{error}"),
            Self::InvalidSnapshot(error) => write!(formatter, "Mere projection: {error}"),
            Self::WrongSession => write!(formatter, "request names another projection session"),
            Self::MissingResource => {
                write!(formatter, "resource was not disclosed by this session")
            },
            Self::OwnershipUnproven => write!(
                formatter,
                "resident edits need the session's one shared host; this host is not it"
            ),
            Self::Live(error) => write!(formatter, "{error}"),
            Self::Settings(error) => write!(formatter, "{error}"),
            Self::NotPinned => write!(formatter, "no pinned view is shown"),
            Self::ResourceDigest(error) => write!(formatter, "Resource digest: {error}"),
        }
    }
}

impl std::error::Error for MereHostError {}

impl From<StoreError> for MereHostError {
    fn from(value: StoreError) -> Self {
        Self::Store(value)
    }
}

impl From<SessionError> for MereHostError {
    fn from(value: SessionError) -> Self {
        Self::Session(value)
    }
}

impl From<incipit_session::live_graph::LiveEditError> for MereHostError {
    fn from(value: incipit_session::live_graph::LiveEditError) -> Self {
        Self::Live(value)
    }
}

impl From<mere::formats::canon::SortedNQuadsError> for MereHostError {
    fn from(value: mere::formats::canon::SortedNQuadsError) -> Self {
        Self::ResourceDigest(value)
    }
}

impl From<crate::resident_host::ResidentSettingsError> for MereHostError {
    fn from(value: crate::resident_host::ResidentSettingsError) -> Self {
        Self::Settings(value)
    }
}

impl From<AccessError> for MereHostError {
    fn from(value: AccessError) -> Self {
        Self::Access(value)
    }
}

impl From<FacetError> for MereHostError {
    fn from(value: FacetError) -> Self {
        Self::Facet(value)
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct PersistedMereHost {
    graph: GraphSnapshot,
    facets: NodeFacetStore,
    projection_epoch: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    placement: Option<PlacementProfile>,
}

pub struct MereHost<B> {
    sessions: MereSessions<B>,
    slots: JsonSlots<B>,
    graph_session: GraphSession<B>,
    retired: Vec<GraphSession<B>>,
    via: String,
    selected_persona: SelectedPersonaRef,
    handlers: HandlerRegistry,
    access_context: AccessContext,
    projection_epoch: u64,
    epoch_stored: u64,
    pub(crate) projection_revision: u64,
    resources: BTreeMap<ContentHash, Vec<u8>>,
    instance_targets: Vec<Option<NodeKey>>,
    instance_slots: slots::InstanceSlots,
    reopened: bool,
    observing: bool,
    launch: u64,
    browsing_idle_gap_ms: Option<u64>,
    projection_session: ProjectionSession,
    session_item: bool,
    resident_publication: bool,
    resident_generation: Option<String>,
    resident_view: crate::resident_host::ResidentView<B>,
    served_registry: std::sync::Mutex<cartography::canvas::ChannelRegistry>,
    attention: BTreeMap<String, incipit::view::AttentionState>,
    pin: Option<crate::PinnedView>,
    scene_engine: Option<pin::SceneEngine>,
}

#[path = "mere_host_attention.rs"]
mod attention;
#[path = "mere_host_coupling.rs"]
mod coupling;
#[path = "mere_host_pin.rs"]
mod pin;
pub use pin::HistoricalGraphScene;
#[path = "mere_host_resident_view.rs"]
mod resident_presentation;
#[path = "mere_host_resident.rs"]
mod resident_transaction;
#[path = "mere_host_slots.rs"]
mod slots;

pub struct Staged {
    current: Pending,
    retired: Vec<Pending>,
}

impl Staged {
    pub fn is_empty(&self) -> bool {
        self.retired
            .iter()
            .chain([&self.current])
            .all(Pending::is_empty)
    }

    pub async fn write<T: Backend>(&self, backend: &T) -> Result<(), MereHostError> {
        for pending in self.retired.iter().chain([&self.current]) {
            if !pending.is_empty() {
                backend.apply(pending.ops()).await?;
            }
        }
        Ok(())
    }
}

pub struct Candidate<B> {
    session: GraphSession<B>,
    projection_revision: u64,
}

impl<B> Candidate<B> {
    fn exchange(&mut self, host: &mut MereHost<B>) {
        std::mem::swap(&mut self.session, &mut host.graph_session);
        std::mem::swap(&mut self.projection_revision, &mut host.projection_revision);
    }
}

fn saved_at(saved_at_secs: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(saved_at_secs)
}

fn encode_view(state: &ViewIntent) -> ViewState {
    ViewState::encode(VIEW_INTENT_SCHEMA, state).expect("a view intent encodes as JSON")
}

fn author_of(persona: &SelectedPersonaRef, via: &str) -> Author {
    Author::person(persona.persona.clone()).via(via)
}

impl<B: Backend + Clone> MereHost<B> {
    pub fn begin_recorded_session(&mut self) {
        self.graph_session = self.sessions.begin_recorded(self.author(), None);
    }
}

impl<B: Backend + Clone> MereHost<B> {
    fn assemble(
        backend: B,
        graph_session: GraphSession<B>,
        selected_persona: SelectedPersonaRef,
        handlers: HandlerRegistry,
        access_context: AccessContext,
        epoch: (u64, u64),
        reopened: bool,
    ) -> Self {
        Self {
            sessions: MereSessions::new(backend.clone()),
            slots: JsonSlots::new(backend),
            graph_session,
            retired: Vec::new(),
            via: GRAPHSHELL.to_string(),
            selected_persona,
            handlers,
            access_context,
            projection_epoch: epoch.0,
            epoch_stored: epoch.1,
            projection_revision: 1,
            resources: BTreeMap::new(),
            instance_targets: Vec::new(),
            instance_slots: Default::default(),
            reopened,
            observing: false,
            launch: 0,
            browsing_idle_gap_ms: None,
            projection_session: ProjectionSession(LOCAL_SESSION.to_string()),
            session_item: false,
            resident_publication: false,
            resident_generation: None,
            resident_view: Default::default(),
            served_registry: std::sync::Mutex::new(cartography::canvas::ChannelRegistry::new()),
            attention: BTreeMap::new(),
            pin: None,
            scene_engine: None,
        }
    }

    async fn advance_epoch(slots: &JsonSlots<B>, fallback: u64) -> Result<u64, MereHostError> {
        let stored: Option<u64> = slots.load(EPOCH_SLOT).await?;
        let epoch = stored.unwrap_or(fallback).wrapping_add(1);
        slots.save(EPOCH_SLOT, &epoch).await?;
        Ok(epoch)
    }

    pub fn empty(
        backend: B,
        selected_persona: SelectedPersonaRef,
        handlers: HandlerRegistry,
        access_context: AccessContext,
    ) -> Self {
        let graph_session = MereSessions::new(backend.clone())
            .begin(author_of(&selected_persona, GRAPHSHELL), None);
        Self::assemble(
            backend,
            graph_session,
            selected_persona,
            handlers,
            access_context,
            (1, 0),
            false,
        )
    }

    pub async fn open(
        backend: B,
        selected_persona: SelectedPersonaRef,
        handlers: HandlerRegistry,
        access_context: AccessContext,
    ) -> Result<Self, MereHostError> {
        let sessions = MereSessions::new(backend.clone());
        let slots = JsonSlots::new(backend.clone());
        let author = author_of(&selected_persona, GRAPHSHELL);
        let (graph_session, fallback, reopened) = match sessions.latest_live().await? {
            Some(latest) => (sessions.open(latest.session_id).await?, 0, true),
            None if !sessions.list().await?.is_empty() => (sessions.begin(author, None), 0, false),
            None => match slots.load::<PersistedMereHost>(HOST_SLOT).await? {
                Some(saved) => {
                    let mut graph =
                        materialize_snapshot_with::<Graph>(&saved.graph, saved.placement).map_err(
                            |error| MereHostError::InvalidSnapshot(format!("{HOST_SLOT}: {error}")),
                        )?;
                    graph.overlay_facets(saved.facets).map_err(|error| {
                        MereHostError::InvalidSnapshot(format!("{HOST_SLOT}: {error}"))
                    })?;
                    let mut migrated = match saved.placement {
                        Some(PlacementProfile::RecordedStrataV1) => {
                            sessions.begin_recorded(author, Some(graph))
                        },
                        _ => sessions.begin(author, Some(graph)),
                    };
                    let pending = migrated.pending(wall_clock_now())?;
                    backend.apply(pending.ops()).await?;
                    migrated.stored(pending);
                    (migrated, saved.projection_epoch, true)
                },
                None => (sessions.begin(author, None), 0, false),
            },
        };
        let epoch = Self::advance_epoch(&slots, fallback).await?;
        let mut host = Self::assemble(
            backend,
            graph_session,
            selected_persona,
            handlers,
            access_context,
            (epoch, epoch),
            reopened,
        );
        host.load_attention().await?;
        Ok(host)
    }

    pub async fn observe(
        backend: B,
        selected_persona: SelectedPersonaRef,
        handlers: HandlerRegistry,
        access_context: AccessContext,
    ) -> Result<Self, MereHostError> {
        let sessions = MereSessions::new(backend.clone());
        let slots = JsonSlots::new(backend.clone());
        let (graph_session, reopened) = match sessions.latest_live().await? {
            Some(latest) => (sessions.open(latest.session_id).await?, true),
            None => (
                sessions.begin(author_of(&selected_persona, GRAPHSHELL), None),
                false,
            ),
        };
        let epoch = slots.load::<u64>(EPOCH_SLOT).await?.unwrap_or(0);
        let mut host = Self::assemble(
            backend,
            graph_session.observe(),
            selected_persona,
            handlers,
            access_context,
            (epoch, epoch),
            reopened,
        );
        host.observing = true;
        host.load_attention().await?;
        Ok(host)
    }

    pub async fn open_session(
        backend: B,
        id: SessionId,
        selected_persona: SelectedPersonaRef,
        handlers: HandlerRegistry,
        access_context: AccessContext,
    ) -> Result<Self, MereHostError> {
        Self::open_session_checked(
            backend,
            id,
            selected_persona,
            handlers,
            access_context,
            None,
        )
        .await
    }

    pub async fn open_session_checked(
        backend: B,
        id: SessionId,
        selected_persona: SelectedPersonaRef,
        handlers: HandlerRegistry,
        access_context: AccessContext,
        validator: Option<crate::GraphValidator>,
    ) -> Result<Self, MereHostError> {
        let mut graph_session = MereSessions::new(backend.clone()).open(id).await?;
        if let Some(validator) = validator {
            graph_session = graph_session.with_validator(validator)?;
        }
        let epoch = Self::advance_epoch(&JsonSlots::new(backend.clone()), 0).await?;
        let mut host = Self::assemble(
            backend,
            graph_session,
            selected_persona,
            handlers,
            access_context,
            (epoch, epoch),
            true,
        );
        host.load_attention().await?;
        Ok(host)
    }

    #[cfg(test)]
    pub(crate) fn begin_session(&mut self, graph: Graph) {
        self.begin_profiled_session(graph, None)
            .expect("unqualified supplied graph has no legacy activation");
    }

    pub fn begin_profiled_session(
        &mut self,
        graph: Graph,
        placement: Option<PlacementProfile>,
    ) -> Result<(), MereHostError> {
        graph
            .validate_active_resource_assertion_handles()
            .map_err(|error| MereHostError::InvalidSnapshot(error.to_string()))?;
        let mut next = match placement {
            Some(PlacementProfile::LegacySurfaceV1) => {
                return Err(MereHostError::InvalidSnapshot(
                    "legacy graph placement requires qualified durable replay".into(),
                ));
            },
            Some(PlacementProfile::RecordedStrataV1) => {
                self.sessions.begin_recorded(self.author(), Some(graph))
            },
            None => self.sessions.begin(self.author(), Some(graph)),
        };
        next.set_current_session(self.launch);
        if let Some(idle_gap_ms) = self.browsing_idle_gap_ms {
            next.set_browsing_idle_gap_ms(idle_gap_ms);
        }
        self.retired
            .push(std::mem::replace(&mut self.graph_session, next));
        *self
            .served_registry
            .get_mut()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) =
            cartography::canvas::ChannelRegistry::new();
        self.projection_epoch = self.projection_epoch.wrapping_add(1);
        self.projection_revision = 1;
        self.resources.clear();
        self.instance_targets.clear();
        self.scene_engine = None;
        self.attention.clear();
        Ok(())
    }
}

impl<B: Backend> MereHost<B> {
    pub fn snapshot_placement(&self) -> Option<PlacementProfile> {
        self.graph_session
            .placement()
            .map(|_| PlacementProfile::RecordedStrataV1)
    }
}

impl<B: LegacyTransactionBackend> MereHost<B> {
    pub async fn persist(&mut self, saved_at_secs: u64) -> Result<(), MereHostError> {
        if self.observing {
            return if self.has_unstored() {
                self.ensure_storing()
            } else {
                Ok(())
            };
        }
        let at = saved_at(saved_at_secs);
        for session in &mut self.retired {
            session.flush(at).await?;
        }
        self.retired.clear();
        self.graph_session.flush(at).await?;
        if self.epoch_stored != self.projection_epoch {
            self.slots.save(EPOCH_SLOT, &self.projection_epoch).await?;
            self.epoch_stored = self.projection_epoch;
        }
        Ok(())
    }

    pub async fn checkpoint_ahead(&mut self, rest: impl AsyncFn()) -> Result<bool, MereHostError> {
        if self.observing {
            return Ok(false);
        }
        Ok(self.graph_session.checkpoint_ahead(rest).await?)
    }
}

impl<B: LegacyTransactionBackend + Clone> MereHost<B> {
    pub fn edit_candidate<R, E>(
        &mut self,
        change: impl FnOnce(&mut Self) -> Result<R, E>,
    ) -> Result<(Candidate<B>, R), E> {
        let mut candidate = self.candidate();
        self.within_candidate(&mut candidate, change)
            .map(|value| (candidate, value))
    }

    pub fn candidate(&self) -> Candidate<B> {
        Candidate {
            session: self.graph_session.detached_candidate(),
            projection_revision: self.projection_revision,
        }
    }

    pub fn within_candidate<R>(
        &mut self,
        candidate: &mut Candidate<B>,
        change: impl FnOnce(&mut Self) -> R,
    ) -> R {
        candidate.exchange(self);
        let result = change(self);
        candidate.exchange(self);
        result
    }

    pub async fn commit_candidate(
        &mut self,
        candidate: Candidate<B>,
        saved_at_secs: u64,
        extra: CommitExtra,
    ) -> Result<(), MereHostError> {
        self.ensure_storing()?;
        let at = saved_at(saved_at_secs);
        for session in &mut self.retired {
            session.flush(at).await?;
        }
        self.retired.clear();
        self.graph_session
            .commit_candidate(candidate.session, at, false, extra)
            .await?;
        self.projection_revision = candidate.projection_revision;
        Ok(())
    }
}

impl<B: Backend> MereHost<B> {
    pub fn is_observing(&self) -> bool {
        self.observing
    }

    fn ensure_storing(&self) -> Result<(), MereHostError> {
        if self.observing {
            return Err(SessionError::Observing(self.graph_session.id()).into());
        }
        Ok(())
    }
}

impl<B: Backend> MereHost<B> {
    pub fn prepare_store(&self, saved_at_secs: u64) -> Result<Staged, MereHostError> {
        self.ensure_storing()?;
        let at = saved_at(saved_at_secs);
        let retired = self
            .retired
            .iter()
            .map(|session| session.pending(at))
            .collect::<Result<Vec<_>, _>>()?;
        let current = self.graph_session.pending(at)?;
        Ok(Staged { current, retired })
    }

    pub fn has_unstored(&self) -> bool {
        !self.retired.is_empty() || self.graph_session.has_unstored()
    }

    pub fn store(&self) -> B
    where
        B: Clone,
    {
        self.slots.backend().clone()
    }

    pub fn staged(&mut self, staged: Staged) {
        let count = staged.retired.len();
        for (session, pending) in self.retired.iter_mut().zip(staged.retired) {
            session.stored(pending);
        }
        self.retired.drain(..count);
        self.graph_session.stored(staged.current);
    }

    pub fn graph(&self) -> &Graph {
        self.graph_session.graph()
    }

    pub fn was_reopened(&self) -> bool {
        self.reopened
    }

    pub fn with_graph_validator(
        mut self,
        validator: crate::GraphValidator,
    ) -> Result<Self, MereHostError> {
        self.graph_session = self.graph_session.with_validator(validator)?;
        Ok(self)
    }

    pub fn with_graph_admission_validator(
        mut self,
        validator: crate::GraphAdmissionValidator,
    ) -> Self {
        self.graph_session = self.graph_session.with_admission_validator(validator);
        self
    }

    pub fn graph_session(&self) -> &GraphSession<B> {
        &self.graph_session
    }

    pub fn link_source(&self) -> LinkSource {
        let manifest = self.graph_session.manifest();
        LinkSource::Available {
            binding: SourceBinding {
                authority: "mere".into(),
                domain: "graph-session".into(),
                resource: format!(
                    "session:{}/graph:{}",
                    manifest.session_id.as_uuid(),
                    manifest.root_graph_id.as_uuid()
                ),
            },
            revision: LinkSourceRevision::Unavailable {
                reason: "The live MereHost graph has no qualified immutable public revision; journal prefixes and runtime generations are not durable revisions".into(),
            },
        }
    }

    pub fn selected_persona(&self) -> &SelectedPersonaRef {
        &self.selected_persona
    }

    pub fn session(&self) -> ProjectionSession {
        self.projection_session.clone()
    }

    pub fn with_projection_session(mut self, session: ProjectionSession) -> Self {
        self.projection_session = session;
        self
    }

    pub fn with_launch(mut self, launch: u64) -> Self {
        self.launch = launch;
        self.graph_session.set_current_session(launch);
        self
    }

    pub fn with_browsing_idle_gap_ms(mut self, idle_gap_ms: u64) -> Self {
        self.browsing_idle_gap_ms = Some(idle_gap_ms);
        self.graph_session.set_browsing_idle_gap_ms(idle_gap_ms);
        self
    }

    pub fn with_resident_publication(mut self) -> Self {
        self.resident_publication = true;
        self
    }

    pub fn resident_publication(&self) -> bool {
        self.resident_publication
    }

    pub fn resident_generation(&self) -> Option<&str> {
        self.resident_generation.as_deref()
    }

    pub fn install_published_generation(&mut self, generation: String) {
        self.resident_generation = Some(generation);
        self.projection_revision = self.projection_revision.wrapping_add(1);
    }

    pub fn is_reopened(&self) -> bool {
        self.reopened
    }

    pub fn sessions(&self) -> &MereSessions<B> {
        &self.sessions
    }

    pub fn has_retired(&self) -> bool {
        !self.retired.is_empty()
    }

    pub fn graph_session_mut(&mut self) -> &mut GraphSession<B> {
        &mut self.graph_session
    }

    pub fn with_session_item(mut self) -> Self {
        self.session_item = true;
        self
    }

    pub fn session_instance(&self) -> Option<InstanceId> {
        self.session_item.then_some(SESSION_ITEM_INSTANCE)
    }

    fn node_offset(&self) -> u32 {
        u32::from(self.session_item)
    }

    pub fn projection_revision(&self) -> Revision {
        Revision(self.projection_revision)
    }

    pub fn projection_epoch(&self) -> SceneEpoch {
        SceneEpoch(self.projection_epoch)
    }

    pub fn set_access_context(&mut self, context: AccessContext) {
        self.access_context = context;
    }

    pub fn access_history_for(&self, address: &str) -> Result<AccessHistory, MereHostError> {
        let (key, _) = self
            .graph()
            .get_node_by_url(address)
            .ok_or(AccessError::UnknownNode)?;
        Ok(access_history(self.graph(), key)?)
    }

    pub fn facet_value(&self, address: &str, facet: &str) -> Option<&Value> {
        let (_, node) = self.graph().get_node_by_url(address)?;
        self.graph().facets().get(&node.id, &FacetId::new(facet))
    }

    pub fn instance_for_address(&self, address: &str) -> Option<InstanceId> {
        self.instance_targets
            .iter()
            .position(|key| {
                key.and_then(|key| self.scene_graph().get_node(key))
                    .is_some_and(|node| node.url() == address)
            })
            .map(|index| InstanceId(index as u32 + self.node_offset()))
    }

    pub fn local_request(&self) -> ProjectionRequest {
        ProjectionRequest {
            version: ProtocolVersion::V1,
            session: self.session(),
            score: self.score(),
        }
    }

    pub(crate) fn score(&self) -> Score {
        self.served_layout()
            .score
            .unwrap_or_else(|| Score::new(Arrangement::Spiral(Default::default())))
    }

    fn served_layout(&self) -> cartography::canvas::CanvasStrategyProjection {
        let extents: HashMap<NodeKey, (f32, f32)> = self
            .scene_graph()
            .nodes()
            .map(|(key, _)| (key, SERVED_FOOTPRINT))
            .collect();
        let mut registry = self
            .served_registry
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        cartography::canvas::project_canvas_strategy_with_score_for_view(
            &mut registry,
            "phyllotaxis.default",
            self.scene_graph(),
            None,
            SERVED_VIEWPORT.0,
            SERVED_VIEWPORT.1,
            None,
            Some(&extents),
            true,
            SERVED_ZOOM,
            None,
        )
    }

    fn author(&self) -> Author {
        author_of(&self.selected_persona, &self.via)
    }

    fn edit_graph<R>(&mut self, edit: impl FnOnce(&mut Graph) -> R) -> Result<R, MereHostError> {
        let author = self.author();
        Ok(self.graph_session.edit_now(author, edit)?.0)
    }

    pub fn through<R>(&mut self, via: String, work: impl FnOnce(&mut Self) -> R) -> R {
        let outer = std::mem::replace(&mut self.via, via);
        let result = work(self);
        self.via = outer;
        result
    }

    pub fn set_facet(
        &mut self,
        key: NodeKey,
        facet: &str,
        value: Value,
    ) -> Result<(), MereHostError> {
        self.graph().get_node(key).ok_or(AccessError::UnknownNode)?;
        let result = self.edit_graph(|graph| {
            apply_graph_delta(
                graph,
                GraphDelta::SetNodeFacet {
                    key,
                    facet: facet.to_string(),
                    value,
                },
            )
        })?;
        if matches!(
            result,
            kernel::graph::apply::GraphDeltaResult::NodeMetadataUpdated(true)
        ) {
            self.projection_revision = self.projection_revision.wrapping_add(1);
        }
        Ok(())
    }

    pub fn mutate_product_graph<R>(
        &mut self,
        mutate: impl FnOnce(&mut Graph) -> R,
    ) -> Result<R, MereHostError> {
        let result = self.edit_graph(mutate)?;
        self.projection_revision = self.projection_revision.wrapping_add(1);
        Ok(result)
    }

    pub fn apply_edits(&mut self, edits: Vec<CapturedDelta>) -> Result<(), MereHostError> {
        let author = self.author();
        self.graph_session.apply_now(author, edits)?;
        self.projection_revision = self.projection_revision.wrapping_add(1);
        Ok(())
    }

    pub async fn undo(&mut self, via: &str) -> Result<Option<Reverted>, MereHostError> {
        let author = author_of(&self.selected_persona, via);
        let reverted = self.graph_session.undo(author).await?;
        self.bump_if(reverted.is_some());
        Ok(reverted)
    }

    pub async fn redo(&mut self, via: &str) -> Result<Option<Reverted>, MereHostError> {
        let author = author_of(&self.selected_persona, via);
        let reverted = self.graph_session.redo(author).await?;
        self.bump_if(reverted.is_some());
        Ok(reverted)
    }

    pub fn undo_now(&mut self, via: &str) -> Result<Option<Reverted>, MereHostError> {
        let author = author_of(&self.selected_persona, via);
        let reverted = self.graph_session.undo_now(author)?;
        self.bump_if(reverted.is_some());
        Ok(reverted)
    }

    pub fn redo_now(&mut self, via: &str) -> Result<Option<Reverted>, MereHostError> {
        let author = author_of(&self.selected_persona, via);
        let reverted = self.graph_session.redo_now(author)?;
        self.bump_if(reverted.is_some());
        Ok(reverted)
    }

    pub async fn set_view(
        &mut self,
        via: &str,
        view: &str,
        state: ViewIntent,
    ) -> Result<(), MereHostError> {
        let key = ViewKey::new(via, view)?;
        let author = author_of(&self.selected_persona, via);
        self.graph_session
            .set_view(author, key, encode_view(&state))
            .await?;
        Ok(())
    }

    pub fn view(&self, via: &str, view: &str) -> Option<ViewIntent> {
        let key = ViewKey::new(via, view).ok()?;
        decode_view(self.graph_session.view(&key)?)
    }

    pub fn set_view_now(
        &mut self,
        via: &str,
        view: &str,
        state: ViewIntent,
    ) -> Result<(), MereHostError> {
        let key = ViewKey::new(via, view)?;
        let author = author_of(&self.selected_persona, via);
        self.graph_session
            .set_view_now(author, key, encode_view(&state))?;
        Ok(())
    }

    pub async fn archive_receipt(&mut self, via: &str, id: String) -> Result<(), MereHostError> {
        let id = incipit_session::graph_codicil::parse_codicil_id(&id)
            .map_err(pandect::SessionError::Corrupt)?;
        self.graph_session
            .archived(author_of(&self.selected_persona, via), id)
            .await?;
        Ok(())
    }

    pub async fn trash(&mut self, via: &str) -> Result<(), MereHostError> {
        let author = author_of(&self.selected_persona, via);
        self.graph_session.trash(author, wall_clock_now()).await?;
        Ok(())
    }

    pub async fn restore(&mut self, via: &str) -> Result<(), MereHostError> {
        let author = author_of(&self.selected_persona, via);
        self.graph_session.restore(author, wall_clock_now()).await?;
        Ok(())
    }

    pub async fn plan_merge(
        &self,
        sessions: &crate::MereSessions<B>,
        source: &MereHost<B>,
    ) -> Result<crate::PendingMerge, MereHostError>
    where
        B: Clone,
    {
        Ok(sessions
            .merge_in(&self.graph_session, &source.graph_session)
            .await?)
    }

    pub async fn apply_merge(
        &mut self,
        sessions: &crate::MereSessions<B>,
        source: &mut MereHost<B>,
        pending: crate::PendingMerge,
        choices: &BTreeMap<kernel::graph::Part, pandect::MergeChoice>,
        via: &str,
    ) -> Result<(), MereHostError>
    where
        B: Clone,
    {
        let author = author_of(&self.selected_persona, via);
        sessions
            .apply_merge(
                &mut self.graph_session,
                &mut source.graph_session,
                pending,
                choices,
                author,
            )
            .await?;
        self.bump_if(true);
        source.bump_if(true);
        Ok(())
    }

    pub async fn reload_merged_mark(&mut self) -> Result<(), MereHostError> {
        self.graph_session.reload_merged_mark().await?;
        self.bump_if(true);
        Ok(())
    }

    fn bump_if(&mut self, changed: bool) {
        if changed {
            self.projection_revision = self.projection_revision.wrapping_add(1);
        }
    }

    fn build_snapshot(
        &mut self,
        epoch: Option<SceneEpoch>,
    ) -> Result<ProjectionSnapshot, MereHostError> {
        let engine = self.stamp_scene()?;
        let epoch = epoch.unwrap_or_else(|| self.projection_epoch());
        let layout = self.served_layout();
        let rungs: HashMap<&str, &Representation> = layout
            .score
            .iter()
            .flat_map(|score| score.items.iter())
            .filter(|item| item.source.adapter == cartography::canvas::MERE_GRAPH_ADAPTER)
            .map(|item| (item.source.id.as_str(), &item.representation))
            .collect();
        let mut scene = Scene::new();
        let mut interner = SourceInterner::for_scene(&scene);
        let mut presentation = PresentationManifest::default();
        let mut resources = BTreeMap::new();
        let mut instance_targets = Vec::with_capacity(layout.positions.len());
        let mut instance_of = HashMap::with_capacity(layout.positions.len());
        let mut position_of = HashMap::with_capacity(layout.positions.len());
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;

        let offset = self.node_offset();
        if self.session_item {
            let (left, top) = layout
                .positions
                .iter()
                .fold((f32::INFINITY, f32::INFINITY), |(x, y), (_, at)| {
                    (x.min(at.x), y.min(at.y))
                });
            let position = if layout.positions.is_empty() {
                Vec2::new(0.0, 0.0)
            } else {
                Vec2::new(left, top - 2.0 * SERVED_FOOTPRINT.1)
            };
            min_x = min_x.min(position.x);
            min_y = min_y.min(position.y);
            max_x = max_x.max(position.x);
            max_y = max_y.max(position.y);
            let id = self.graph_session.id().as_uuid().to_string();
            let source =
                interner.intern(&mut scene, SourceRef::new(wire::SESSION_ITEM_SOURCE, &id));
            scene.items.push(ProjectedItem {
                source,
                space: Scene::WORLD,
                transform: Transform2::translation(position.x, position.y),
                footprint: Footprint::Rect {
                    size: Size2::new(SERVED_FOOTPRINT.0, SERVED_FOOTPRINT.1),
                },
                representation: Representation::Card,
                layer: 0,
                visible: true,
                hit: None,
                channels: Vec::new(),
            });
            let graph_bytes = serde_json::to_vec(&wire::SessionGraphV1 {
                schema: wire::SESSION_GRAPH_SCHEMA.into(),
                application: self.via.clone(),
                views: self
                    .graph_session
                    .views()
                    .filter(|(key, _)| key.app() == self.via)
                    .filter_map(|(key, state)| Some((key.view().to_owned(), decode_view(state)?)))
                    .collect(),
                attention: self.attention_of_app(),
                session: self.graph_session.id(),
                read_only: self.pin.is_some() || self.graph_session.manifest().codicil_read_only,
                epoch,
                revision: self.projection_revision(),
                graph: self.scene_graph().to_snapshot_at(0),
                facets: self.scene_graph().facets().clone(),
            })
            .expect("the session graph always serializes");
            let graph_resource = ContentHash::of(&graph_bytes);
            resources.insert(graph_resource, graph_bytes);
            let mut card = session_item::card(&self.graph_session);
            card.media.push(graph_resource);
            let bytes = serde_json::to_vec(&card).expect("PortableCardV1 always serializes");
            let resource = ContentHash::of(&bytes);
            let key = PresentationKey(format!("{}:{id}", wire::SESSION_ITEM_SOURCE));
            presentation.bindings.push(PresentationBinding {
                instance: SESSION_ITEM_INSTANCE,
                key: key.clone(),
            });
            presentation.offers.insert(
                key,
                vec![PresentationOffer {
                    codec: PresentationCodec::PortableCardV1,
                    resource,
                    byte_size: bytes.len() as u64,
                    requires: PresentationCapability::PortableCard,
                    semantics: PresentationSemantics {
                        label: card.title.clone(),
                        role: SemanticRole::Article,
                        bounds: BoundsRelationship::FillFootprint,
                        actions: session_item::actions(),
                    },
                }],
            );
            resources.insert(resource, bytes);
        }

        let ids: Vec<(uuid::Uuid, SourceRef)> = layout
            .positions
            .iter()
            .map(|(key, _)| {
                let id = self
                    .scene_graph()
                    .get_node(*key)
                    .expect("Mere canvas returned a key from this graph")
                    .id;
                (id, SourceRef::new("mere.graph", id.to_string()))
            })
            .collect();
        let placed = self.instance_slots.place(self.projection_epoch, &ids);
        for (slot, rank) in placed.rank.iter().copied().enumerate() {
            let Some(rank) = rank else {
                let source = interner.intern(&mut scene, placed.source[slot].clone());
                scene.items.push(slots::left(source));
                instance_targets.push(None);
                continue;
            };
            let (key, position) = layout.positions[rank];
            let node = self
                .scene_graph()
                .get_node(key)
                .expect("Mere canvas returned a key from this graph");
            let instance = InstanceId(slot as u32 + offset);
            instance_targets.push(Some(key));
            instance_of.insert(key, instance);
            position_of.insert(key, position);
            min_x = min_x.min(position.x);
            min_y = min_y.min(position.y);
            max_x = max_x.max(position.x);
            max_y = max_y.max(position.y);

            let source = interner.intern(
                &mut scene,
                SourceRef::new("mere.graph", node.id.to_string()),
            );
            scene.items.push(ProjectedItem {
                source,
                space: Scene::WORLD,
                transform: Transform2::translation(position.x, position.y),
                footprint: Footprint::Rect {
                    size: Size2::new(SERVED_FOOTPRINT.0, SERVED_FOOTPRINT.1),
                },
                representation: rungs
                    .get(node.id.to_string().as_str())
                    .map(|rung| (*rung).clone())
                    .unwrap_or(Representation::Glyph),
                layer: 0,
                visible: true,
                hit: None,
                channels: Vec::new(),
            });

            let kind = node.primary_address().address_kind();
            let mut tags: Vec<String> = self
                .scene_graph()
                .node_content_tags(key)
                .unwrap_or_default()
                .into_iter()
                .collect();
            tags.sort();
            let card = PortableCardV1 {
                title: node.title.clone(),
                values: vec![
                    CardValueV1 {
                        label: "Address".to_string(),
                        value: node.url().to_string(),
                    },
                    CardValueV1 {
                        label: "Kind".to_string(),
                        value: address_kind_label(kind).to_string(),
                    },
                    CardValueV1 {
                        label: "Accesses".to_string(),
                        value: access_history(self.scene_graph(), key)?
                            .records
                            .len()
                            .to_string(),
                    },
                ],
                badges: tags,
                media: Vec::new(),
            };
            let bytes =
                serde_json::to_vec(&card).expect("PortableCardV1 fixture always serializes");
            let resource = ContentHash::of(&bytes);
            let key_ref = PresentationKey(format!("mere:{}", node.id));
            let mut semantics = PresentationSemantics {
                label: node.title.clone(),
                role: SemanticRole::Article,
                bounds: BoundsRelationship::FillFootprint,
                actions: Vec::new(),
            };
            self.handlers.attach_actions(&mut semantics, kind);
            presentation.bindings.push(PresentationBinding {
                instance,
                key: key_ref.clone(),
            });
            presentation.offers.insert(
                key_ref,
                vec![PresentationOffer {
                    codec: PresentationCodec::PortableCardV1,
                    resource,
                    byte_size: bytes.len() as u64,
                    requires: PresentationCapability::PortableCard,
                    semantics,
                }],
            );
            resources.insert(resource, bytes);
        }

        let mut routed_links = BTreeSet::new();
        for (relation_key, relation) in self.scene_graph().projected_relations() {
            let Some(key) =
                routed_link_key(self.scene_graph(), relation_key, relation.from, relation.to)
            else {
                continue;
            };
            let display_pair = if relation.from <= relation.to {
                (relation.from, relation.to)
            } else {
                (relation.to, relation.from)
            };
            if !routed_links.insert((key.clone(), display_pair)) {
                continue;
            }
            let from_id = self
                .scene_graph()
                .get_node(relation.from)
                .ok_or(MereHostError::MissingResource)?
                .id;
            let to_id = self
                .scene_graph()
                .get_node(relation.to)
                .ok_or(MereHostError::MissingResource)?
                .id;
            let reading = cartography::canvas::link_reading::read_link(
                self.scene_graph(),
                from_id,
                to_id,
                self.link_source(),
            )
            .map_err(MereHostError::InvalidSnapshot)?;
            let summary = reading
                .links
                .iter()
                .find(|link| link.key == key)
                .ok_or_else(|| {
                    MereHostError::InvalidSnapshot(
                        "A routed source link was absent from its reading".into(),
                    )
                })?
                .rest_summary(&from_id.to_string(), &to_id.to_string());
            let (Some(&from), Some(&to)) = (
                instance_of.get(&relation.from),
                instance_of.get(&relation.to),
            ) else {
                continue;
            };
            let from_position = position_of[&relation.from];
            let to_position = position_of[&relation.to];
            scene.relations.push(RoutedRelation {
                form: Default::default(),
                from,
                to,
                space: Scene::WORLD,
                points: vec![
                    Vec2::new(from_position.x, from_position.y),
                    Vec2::new(to_position.x, to_position.y),
                ],
                kind: Some(
                    match key.stratum {
                        LinkStratum::Surface => "link.surface",
                        LinkStratum::Resource => "link.resource",
                    }
                    .into(),
                ),
                weight: Some(1.0),
                link_key: Some(key),
                marks: summary.marks,
                strength: Some(summary.strength),
            });
        }

        scene.bounds = if layout.positions.is_empty() {
            let size = if self.session_item {
                Size2::new(SERVED_FOOTPRINT.0, SERVED_FOOTPRINT.1)
            } else {
                Size2::new(0.0, 0.0)
            };
            Rect::new(Vec2::new(0.0, 0.0), size)
        } else {
            Rect::new(
                Vec2::new(min_x - 120.0, min_y - 56.0),
                Size2::new(
                    max_x - min_x + SERVED_FOOTPRINT.0,
                    max_y - min_y + SERVED_FOOTPRINT.1,
                ),
            )
        };
        scene.generation = self.projection_revision;
        let mut scene = SceneSnapshot::from_dense(epoch, Revision(self.projection_revision), scene)
            .map_err(|error| MereHostError::InvalidSnapshot(format!("{error:?}")))?
            .with_engine_revision(engine);
        slots::settle(&mut scene, &placed, offset, self.session_item)
            .map_err(|error| MereHostError::InvalidSnapshot(format!("{error:?}")))?;

        self.resources = resources;
        self.instance_targets = instance_targets;
        Ok(ProjectionSnapshot {
            version: ProtocolVersion::V1,
            session: self.session(),
            scene,
            presentation,
            cache_policy: CachePolicy::default(),
        })
    }
}

#[cfg(any(test, feature = "test-support"))]
pub fn placement_test_graph() -> Graph {
    use mere::model::{PersistedEdge, PersistedSemanticStatement};
    let mut graph = Graph::new();
    let ids = [uuid::Uuid::from_u128(1), uuid::Uuid::from_u128(2)];
    for (id, iri) in ids
        .into_iter()
        .zip(["https://profile.test/", "https://profile.test/child"])
    {
        kernel::graph::apply::add_node(
            &mut graph,
            Some(id),
            iri.into(),
            kernel::geometry::PortablePoint::zero(),
        );
    }
    let mut snapshot = graph.to_snapshot();
    snapshot.edges = vec![
        PersistedEdge {
            from_node_id: ids[0].to_string(),
            to_node_id: ids[1].to_string(),
            semantic: None,
            assertions: Some(vec![PersistedSemanticStatement {
                statement_id: "held-profile-handle".into(),
                predicate: "urn:mere:profile:held-custom".into(),
                label: Some("held Surface claim".into()),
                basis: mere::model::AssertionBasis {
                    note: Some("held Surface claim".into()),
                    ..Default::default()
                },
                graph_scope: mere::model::GraphScope::Default,
                provenance_iri: Some("urn:mere:profile:source".into()),
                asserted_at_ms: Some(42),
                first_asserted_ms: Some(42),
                withdrawn: None,
            }]),
            containment: None,
            imported: None,
            provenance: None,
        }
        .into(),
    ];
    let mut result = Graph::try_from_recorded_snapshot(&snapshot).unwrap();
    result.install_facets(graph.facets().clone()).unwrap();
    result
}

impl<B: Backend> ProjectionCatalog for MereHost<B> {
    fn describe(&self) -> EndpointDescriptor {
        EndpointDescriptor {
            label: "Local Mere graph".to_string(),
            projections: vec![ProjectionOffer {
                label: "Current graph".to_string(),
                request: self.local_request(),
            }],
        }
    }
}

impl<B: Backend> ProjectionSource for MereHost<B> {
    type Error = MereHostError;

    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, Self::Error> {
        if request.session != self.session() || request.version.major != ProtocolVersion::V1.major {
            return Err(MereHostError::WrongSession);
        }
        self.build_snapshot(None)
    }
}

impl<B: Backend> PresentationSource for MereHost<B> {
    type Error = MereHostError;

    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, Self::Error> {
        if request.session != self.session() {
            return Err(MereHostError::WrongSession);
        }
        let bytes = self
            .resources
            .get(&request.resource)
            .cloned()
            .ok_or(MereHostError::MissingResource)?;
        Ok(ResourceResponse {
            session: request.session,
            resource: request.resource,
            bytes,
        })
    }
}

impl<B: Backend> IntentSink for MereHost<B> {
    type Error = MereHostError;

    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, Self::Error> {
        if self.graph_session.manifest().codicil_read_only {
            return Ok(IntentResult::Rejected {
                reason: "read-only codicil thaw; fork before editing".into(),
            });
        }
        if intent.session != self.session() {
            return Err(MereHostError::WrongSession);
        }
        if intent.observed_epoch != SceneEpoch(self.projection_epoch)
            || intent.observed_revision != Revision(self.projection_revision)
        {
            return self.stale_reply();
        }
        if self.engine_moved()? {
            return self.stale_reply();
        }
        let Some(target) = intent
            .target
            .0
            .checked_sub(self.node_offset())
            .and_then(|index| self.instance_targets.get(index as usize).copied().flatten())
            .and_then(|target| self.live_target(target))
        else {
            return Ok(IntentResult::Rejected {
                reason: "intent target is not in the disclosed scene".to_string(),
            });
        };
        let Some(handler_id) = handler_from_intent(&intent.intent) else {
            return Ok(IntentResult::Rejected {
                reason: "intent was not advertised by this endpoint".to_string(),
            });
        };
        let Some(handler) = self.handlers.get(handler_id) else {
            return Ok(IntentResult::Rejected {
                reason: "selected handler is unavailable".to_string(),
            });
        };
        let payload: OpenAddressV1 = match chirograph::wire::decode(&intent.payload) {
            Ok(payload) => payload,
            Err(error) => {
                return Ok(IntentResult::Rejected {
                    reason: format!("open payload is invalid: {error}"),
                });
            },
        };
        let node = self
            .graph()
            .get_node(target)
            .expect("disclosed target remains in the graph");
        if payload.handler != handler.id
            || intent.intent != intent_id(&payload.handler)
            || payload.address != node.url()
            || !handler.supports(node.primary_address().address_kind())
        {
            return Ok(IntentResult::Rejected {
                reason: "open payload does not match the advertised target".to_string(),
            });
        }
        let context = self.access_context.clone();
        self.edit_graph(|graph| record_access(graph, target, &context, &payload.handler))??;
        self.projection_revision = self.projection_revision.wrapping_add(1);
        Ok(IntentResult::Accepted)
    }
}

fn address_kind_label(kind: kernel::address::AddressKind) -> &'static str {
    use kernel::address::AddressKind;
    match kind {
        AddressKind::Http => "web",
        AddressKind::File => "file",
        AddressKind::Data => "data",
        AddressKind::GraphshellClip => "clip",
        AddressKind::Directory => "directory",
        AddressKind::Unknown => "custom",
    }
}

fn routed_link_key(
    graph: &Graph,
    relation: RelationKey,
    from: NodeKey,
    to: NodeKey,
) -> Option<LinkKey> {
    match relation {
        RelationKey::Surface(_) => Some(LinkKey::new(
            LinkStratum::Surface,
            graph.get_node(from)?.id.to_string(),
            graph.get_node(to)?.id.to_string(),
        )),
        RelationKey::Resource(_) => {
            let from = graph.resource(graph.shown_resource_id(from)?)?;
            let to = graph.resource(graph.shown_resource_id(to)?)?;
            Some(LinkKey::new(
                LinkStratum::Resource,
                from.canonical_iri(),
                to.canonical_iri(),
            ))
        },
    }
}

pub fn fixture_handlers() -> HandlerRegistry {
    use kernel::address::AddressKind;
    HandlerRegistry::new(vec![
        crate::handlers::inspect_handler(),
        HandlerOffer {
            id: "system.default".to_string(),
            label: "Open in another application".to_string(),
            explanation: "Ask the native host to hand this address to a selected application."
                .to_string(),
            address_kinds: vec![
                AddressKind::Http,
                AddressKind::File,
                AddressKind::Directory,
                AddressKind::Unknown,
            ],
        },
    ])
}

#[cfg(test)]
mod tests {
    use kernel::graph::fixtures::GraphFixtures;
    use muniment::MemoryBackend;

    use super::*;

    fn selected_persona() -> SelectedPersonaRef {
        SelectedPersonaRef {
            persona: FIXTURE_PERSONA_ADDRESS.to_string(),
            profile: "profile:graphshell-a3".to_string(),
        }
    }

    fn served_rung(snapshot: &ProjectionSnapshot, graph: &Graph, address: &str) -> Representation {
        let id = graph
            .get_node_by_url(address)
            .expect("fixture node")
            .1
            .id
            .to_string();
        snapshot
            .scene
            .active_items_in_order()
            .into_iter()
            .map(|(_, item)| item)
            .find(|item| {
                snapshot.scene.tables.sources[item.source.0 as usize]
                    .as_ref()
                    .is_some_and(|source| source.id == id)
            })
            .map(|item| item.representation.clone())
            .expect("the address is served")
    }

    #[test]
    fn served_snapshot_selects_rungs_from_the_ladder_at_declared_zoom() {
        let mut host =
            MereHost::fixture(MemoryBackend::new(), selected_persona(), fixture_handlers())
                .expect("fixture");
        let oldest = host.graph().get_node_by_url(FIXTURE_WEB_ADDRESS).unwrap().0;
        let newest = host
            .graph()
            .get_node_by_url(FIXTURE_RECEIPT_ADDRESS)
            .unwrap()
            .0;
        assert!(
            host.graph().node_last_visited(oldest) < host.graph().node_last_visited(newest),
            "the fixture must spread visit times or the ladder has nothing to select on"
        );

        let request = host.local_request();
        let snapshot = host.snapshot(request).expect("snapshot");
        assert_eq!(
            served_rung(&snapshot, host.graph(), FIXTURE_RECEIPT_ADDRESS),
            Representation::Glyph,
            "a recent node that is not a document draws as a glyph"
        );

        host.mutate_product_graph(|graph| {
            for key in [oldest, newest] {
                apply_graph_delta(
                    graph,
                    GraphDelta::InsertNodeTag {
                        key,
                        tag: "document".into(),
                    },
                );
            }
        })
        .unwrap();
        let request = host.local_request();
        let snapshot = host.snapshot(request).expect("snapshot");

        assert_eq!(
            served_rung(&snapshot, host.graph(), FIXTURE_WEB_ADDRESS),
            Representation::Glyph,
            "the least recently visited node falls to the ladder's fallback"
        );
        assert_eq!(
            served_rung(&snapshot, host.graph(), FIXTURE_RECEIPT_ADDRESS),
            Representation::Card,
            "a recent document measured at the served footprint earns a card at zoom 1.0"
        );

        let score = host.score();
        let mut compared = 0;
        for (_, item) in snapshot.scene.active_items_in_order() {
            let source = snapshot.scene.tables.sources[item.source.0 as usize]
                .as_ref()
                .expect("served items name a source");
            let scored = score
                .items
                .iter()
                .find(|scored| scored.source == *source)
                .expect("every served item is in the offer's score");
            assert_eq!(scored.representation, item.representation, "{}", source.id);
            compared += 1;
        }
        assert_eq!(
            compared,
            score.items.len(),
            "the score names exactly the served items"
        );
    }

    fn access_context() -> AccessContext {
        AccessContext {
            persona: FIXTURE_PERSONA_ADDRESS.to_string(),
            device: FIXTURE_DEVICE_TWO_ADDRESS.to_string(),
            at_ms: 3_000,
        }
    }

    #[test]
    fn old_host_slot_rejects_surface_resource_handle_collision_before_session_writes() {
        pollster::block_on(async {
            let mut original = placement_test_graph();
            let surface_id = uuid::Uuid::from_u128(1);
            let key = original.get_node_key_by_id(surface_id).unwrap();
            let mut resource_property =
                mere::model::NodeProperty::new("urn:test:predicate".into(), "exact".into())
                    .with_metadata(Some("urn:test:source".into()), Some(42));
            resource_property.statement_id = "resource-literal-handle".into();
            assert!(original.append_shown_properties(key, vec![resource_property.clone()]));
            for placement in [None, Some(PlacementProfile::RecordedStrataV1)] {
                for collision in [false, true] {
                    let backend = MemoryBackend::new();
                    let mut facets = original.facets().clone();
                    let mut property = resource_property.clone();
                    if !collision {
                        property.statement_id = "surface-literal-handle".into();
                    }
                    facets
                        .set(
                            surface_id,
                            periplus::FacetId::new(kernel::graph::node_facets::SEMANTIC_PROPERTIES),
                            serde_json::to_value(vec![property.clone(), property]).unwrap(),
                            &periplus::AcceptAll,
                        )
                        .unwrap();
                    facets
                        .set(
                            surface_id,
                            periplus::FacetId::new("extension.origin-note"),
                            serde_json::json!({"statement_id":"resource-literal-handle"}),
                            &periplus::AcceptAll,
                        )
                        .unwrap();
                    let mut supplied = original.clone();
                    *supplied.facets_mut() = facets.clone();
                    let supplied_backend = MemoryBackend::new();
                    let mut host = MereHost::empty(
                        supplied_backend.clone(),
                        selected_persona(),
                        fixture_handlers(),
                        access_context(),
                    );
                    host.begin_profiled_session(original.clone(), placement)
                        .unwrap();
                    let session = host.graph_session().id();
                    let epoch = host.projection_epoch;
                    let retired = host.retired.len();
                    let before_graph = encoded(host.graph());
                    assert_eq!(
                        host.begin_profiled_session(supplied, placement).is_err(),
                        collision
                    );
                    assert!(supplied_backend.is_empty());
                    if collision {
                        assert_eq!(host.graph_session().id(), session);
                        assert_eq!(host.projection_epoch, epoch);
                        assert_eq!(host.retired.len(), retired);
                        assert_eq!(encoded(host.graph()), before_graph);
                    } else {
                        assert_eq!(
                            host.graph()
                                .resource_properties(original.shown_resource_id(key).unwrap()),
                            vec![resource_property.clone()]
                        );
                        assert_eq!(host.graph().facets(), &facets);
                    }
                    JsonSlots::new(backend.clone())
                        .save(
                            HOST_SLOT,
                            &PersistedMereHost {
                                graph: original.to_snapshot(),
                                facets,
                                projection_epoch: 7,
                                placement,
                            },
                        )
                        .await
                        .unwrap();
                    let before = backend.get(HOST_SLOT).await.unwrap();
                    let opened = MereHost::open(
                        backend.clone(),
                        selected_persona(),
                        fixture_handlers(),
                        access_context(),
                    )
                    .await;
                    assert_eq!(opened.is_err(), collision);
                    assert_eq!(backend.get(HOST_SLOT).await.unwrap(), before);
                    if collision {
                        assert!(backend.get(EPOCH_SLOT).await.unwrap().is_none());
                        assert!(MereSessions::new(backend).list().await.unwrap().is_empty());
                    } else {
                        let graph = opened.unwrap();
                        assert_eq!(
                            graph
                                .graph()
                                .resource_properties(original.shown_resource_id(key).unwrap()),
                            vec![resource_property.clone()]
                        );
                        assert_eq!(
                            graph.graph().facets().get(
                                &surface_id,
                                &periplus::FacetId::new("extension.origin-note")
                            ),
                            Some(&serde_json::json!({"statement_id":"resource-literal-handle"}))
                        );
                    }
                }
            }
        });
    }

    #[test]
    fn explicit_host_profiles_preserve_held_claims_and_refuse_legacy_atomically() {
        pollster::block_on(async {
            let original = placement_test_graph();
            for placement in [None, Some(PlacementProfile::RecordedStrataV1)] {
                let backend = MemoryBackend::new();
                let saved = PersistedMereHost {
                    graph: original.to_snapshot(),
                    facets: original.facets().clone(),
                    projection_epoch: 7,
                    placement,
                };
                JsonSlots::new(backend.clone())
                    .save(HOST_SLOT, &saved)
                    .await
                    .unwrap();
                let host = opened(&backend).await;
                assert_eq!(host.snapshot_placement(), placement);
                assert!(host.graph().to_snapshot().edges.iter().any(|edge| {
                    edge.retained_assertions()
                        .iter()
                        .any(|claim| claim.statement_id == "held-profile-handle")
                }));
                if placement.is_some() {
                    assert_eq!(host.graph().to_snapshot().edges, saved.graph.edges);
                    assert_eq!(
                        host.graph().to_snapshot().resource_edges,
                        saved.graph.resource_edges
                    );
                    let reopened = opened(&backend).await;
                    assert_eq!(reopened.snapshot_placement(), placement);
                    assert_eq!(encoded(reopened.graph()), encoded(host.graph()));
                }
            }
            let backend = MemoryBackend::new();
            let saved = PersistedMereHost {
                graph: original.to_snapshot(),
                facets: original.facets().clone(),
                projection_epoch: 7,
                placement: Some(PlacementProfile::LegacySurfaceV1),
            };
            JsonSlots::new(backend.clone())
                .save(HOST_SLOT, &saved)
                .await
                .unwrap();
            let before = backend.get(HOST_SLOT).await.unwrap();
            assert!(matches!(
                MereHost::open(
                    backend.clone(),
                    selected_persona(),
                    fixture_handlers(),
                    access_context()
                )
                .await,
                Err(MereHostError::InvalidSnapshot(_))
            ));
            assert_eq!(backend.get(HOST_SLOT).await.unwrap(), before);
            assert!(backend.get(EPOCH_SLOT).await.unwrap().is_none());
            assert!(MereSessions::new(backend).list().await.unwrap().is_empty());

            let mut host = MereHost::empty(
                MemoryBackend::new(),
                selected_persona(),
                fixture_handlers(),
                access_context(),
            );
            host.begin_profiled_session(placement_test_graph(), None)
                .unwrap();
            assert_eq!(host.snapshot_placement(), None);
            host.begin_profiled_session(
                placement_test_graph(),
                Some(PlacementProfile::RecordedStrataV1),
            )
            .unwrap();
            let before = encoded(host.graph());
            let session = host.graph_session.id();
            let epoch = host.projection_epoch;
            assert!(
                host.begin_profiled_session(
                    placement_test_graph(),
                    Some(PlacementProfile::LegacySurfaceV1)
                )
                .is_err()
            );
            assert_eq!(host.graph_session.id(), session);
            assert_eq!(host.projection_epoch, epoch);
            assert_eq!(encoded(host.graph()), before);
            assert_eq!(
                host.snapshot_placement(),
                Some(PlacementProfile::RecordedStrataV1)
            );
        });
    }

    #[test]
    fn hosted_projection_lifts_content_and_resource_badges_across_aliases() {
        use kernel::graph::apply::assert_relation;
        let mut host = MereHost::empty(
            MemoryBackend::new(),
            selected_persona(),
            fixture_handlers(),
            access_context(),
        );
        host.begin_profiled_session(
            placement_test_graph(),
            Some(PlacementProfile::RecordedStrataV1),
        )
        .unwrap();
        let first = uuid::Uuid::from_u128(1);
        let alias = uuid::Uuid::from_u128(2);
        let first_key = host.graph().get_node_key_by_id(first).unwrap();
        let resource = host.graph().shown_resource_id(first_key).unwrap();
        host.mutate_product_graph(|graph| {
            apply_graph_delta(
                graph,
                GraphDelta::ReplaySetShownResourceById {
                    surface_id: alias,
                    resource_id: Some(resource),
                },
            )
        });
        let alias_key = host.graph().get_node_key_by_id(alias).unwrap();
        host.mutate_product_graph(|graph| {
            apply_graph_delta(
                graph,
                GraphDelta::SetNodeTitle {
                    key: first_key,
                    title: "first".into(),
                },
            );
            apply_graph_delta(
                graph,
                GraphDelta::InsertNodeTag {
                    key: first_key,
                    tag: "Shared".into(),
                },
            );
        })
        .unwrap();
        host.mutate_product_graph(|graph| {
            assert_relation(
                graph,
                first_key,
                alias_key,
                kernel::graph::RelationClaim::of(mere::profile::core::ids::REL_CITES),
            );
        })
        .unwrap();
        let request = host.local_request();
        let snapshot = host.snapshot(request).unwrap();
        assert_eq!(
            snapshot.scene.tables.relations.len(),
            4,
            "three unordered Resource appearances plus one held Surface link"
        );
        assert_eq!(
            snapshot
                .scene
                .tables
                .relations
                .iter()
                .flatten()
                .filter(|relation| {
                    relation
                        .link_key
                        .as_ref()
                        .is_some_and(|key| key.stratum == scenograph::link::LinkStratum::Resource)
                })
                .count(),
            3,
            "the two directed cross-alias buckets share one resting appearance"
        );
        let shared_cards = |host: &MereHost<MemoryBackend>| {
            host.resources
                .values()
                .filter_map(|bytes| serde_json::from_slice::<PortableCardV1>(bytes).ok())
                .filter(|card| card.badges.iter().any(|tag| tag == "Shared"))
                .count()
        };
        assert_eq!(shared_cards(&host), 2);
        assert!(
            host.resources
                .values()
                .filter_map(|bytes| serde_json::from_slice::<PortableCardV1>(bytes).ok())
                .all(|card| !card.badges.iter().any(|tag| tag == "absent-label"))
        );
        let alias_key = host.graph().get_node_key_by_id(alias).unwrap();
        host.mutate_product_graph(|graph| {
            apply_graph_delta(
                graph,
                GraphDelta::NavigateNode {
                    key: alias_key,
                    url: "https://next-profile.test/".into(),
                },
            )
        });
        let request = host.local_request();
        let snapshot = host.snapshot(request).unwrap();
        assert_eq!(snapshot.scene.tables.relations.len(), 2);
        assert_eq!(shared_cards(&host), 1);
        assert_eq!(host.graph().shown_resource_id(first_key), Some(resource));
    }

    async fn opened(backend: &MemoryBackend) -> MereHost<MemoryBackend> {
        MereHost::open(
            backend.clone(),
            selected_persona(),
            fixture_handlers(),
            access_context(),
        )
        .await
        .expect("open")
    }

    #[test]
    fn a_navigation_in_launch_n_stamps_n() {
        fn navigate(host: &mut MereHost<MemoryBackend>, id: uuid::Uuid, url: &str) {
            let key = host.graph().get_node_key_by_id(id).unwrap();
            host.mutate_product_graph(|graph| {
                apply_graph_delta(
                    graph,
                    GraphDelta::NavigateNode {
                        key,
                        url: url.into(),
                    },
                )
            })
            .unwrap();
        }
        fn stamp(host: &MereHost<MemoryBackend>, id: uuid::Uuid) -> Option<u64> {
            let key = host.graph().get_node_key_by_id(id).unwrap();
            host.graph().node_last_session_visited(key)
        }
        pollster::block_on(async {
            let backend = MemoryBackend::new();
            let mut host = MereHost::empty(
                backend.clone(),
                selected_persona(),
                fixture_handlers(),
                access_context(),
            )
            .with_launch(5);
            let create_address =
                |host: &mut MereHost<MemoryBackend>, address: &str, title: &str| {
                    let id = uuid::Uuid::new_v4();
                    host.mutate_product_graph(|graph| {
                        let key = kernel::graph::apply::add_node(
                            graph,
                            Some(id),
                            address.to_string(),
                            kernel::geometry::PortablePoint::new(0.0, 0.0),
                        );
                        apply_graph_delta(
                            graph,
                            GraphDelta::SetNodeTitle {
                                key,
                                title: title.to_string(),
                            },
                        );
                    })
                    .map(|_| id)
                };
            let first = create_address(&mut host, "https://launch.test/a", "a").unwrap();
            assert_eq!(stamp(&host, first), Some(0), "creating is not navigating");
            navigate(&mut host, first, "https://launch.test/a/next");
            assert_eq!(stamp(&host, first), Some(5));

            host.begin_session(Graph::new());
            let second = create_address(&mut host, "https://launch.test/b", "b").unwrap();
            navigate(&mut host, second, "https://launch.test/b/next");
            assert_eq!(stamp(&host, second), Some(5));
            host.persist(1_800_000_000).await.unwrap();

            let mut next = MereHost::open_session(
                backend.clone(),
                host.graph_session().id(),
                selected_persona(),
                fixture_handlers(),
                access_context(),
            )
            .await
            .unwrap()
            .with_launch(6);
            assert_eq!(stamp(&next, second), Some(5));
            navigate(&mut next, second, "https://launch.test/b/again");
            assert_eq!(stamp(&next, second), Some(6));
        });
    }

    #[test]
    fn browsing_idle_gap_reaches_this_and_later_sessions() {
        let mut host = MereHost::empty(
            MemoryBackend::new(),
            selected_persona(),
            fixture_handlers(),
            access_context(),
        );
        let default = host.graph().browsing_idle_gap_ms();
        let mut host = host.with_browsing_idle_gap_ms(60_000);
        assert_ne!(default, 60_000, "the control starts elsewhere");
        assert_eq!(host.graph().browsing_idle_gap_ms(), 60_000);
        host.begin_session(Graph::new());
        assert_eq!(host.graph().browsing_idle_gap_ms(), 60_000);
    }

    #[test]
    fn link_source_is_session_scoped_and_keeps_revision_unavailable() {
        pollster::block_on(async {
            let backend = MemoryBackend::new();
            let mut host = MereHost::empty(
                backend.clone(),
                selected_persona(),
                fixture_handlers(),
                access_context(),
            );
            let first = host.link_source();
            let session_id = host.graph_session().manifest().session_id;
            let graph_id = host.graph_session().manifest().root_graph_id;
            assert_eq!(
                first,
                LinkSource::Available {
                    binding: SourceBinding {
                        authority: "mere".into(),
                        domain: "graph-session".into(),
                        resource: format!(
                            "session:{}/graph:{}",
                            session_id.as_uuid(),
                            graph_id.as_uuid()
                        ),
                    },
                    revision: LinkSourceRevision::Unavailable {
                        reason: "The live MereHost graph has no qualified immutable public revision; journal prefixes and runtime generations are not durable revisions".into(),
                    },
                }
            );

            host.persist(1_800_000_000).await.unwrap();
            let reopened = opened(&backend).await;
            assert_eq!(reopened.link_source(), first);

            host.begin_profiled_session(placement_test_graph(), None)
                .unwrap();
            let switched = host.link_source();
            assert_ne!(switched, first);
            assert!(matches!(
                switched,
                LinkSource::Available {
                    revision: LinkSourceRevision::Unavailable { .. },
                    ..
                }
            ));
        });
    }

    fn encoded(graph: &Graph) -> (Vec<u8>, Vec<u8>) {
        let mut snapshot = graph.to_snapshot();
        snapshot.timestamp_secs = 0;
        (
            serde_json::to_vec(&snapshot).unwrap(),
            serde_json::to_vec(graph.facets()).unwrap(),
        )
    }

    #[test]
    fn a_store_from_before_sessions_is_read_once_and_left_in_place() {
        pollster::block_on(async {
            let backend = MemoryBackend::new();
            let old =
                MereHost::fixture(MemoryBackend::new(), selected_persona(), fixture_handlers())
                    .expect("fixture");
            let document = PersistedMereHost {
                graph: old.graph().to_snapshot(),
                facets: old.graph().facets().clone(),
                projection_epoch: 7,
                placement: None,
            };
            let slots = JsonSlots::new(backend.clone());
            slots.save(HOST_SLOT, &document).await.expect("old slot");
            let slot_bytes = backend.get(HOST_SLOT).await.unwrap();

            let migrated = opened(&backend).await;
            assert!(migrated.was_reopened());
            let mut expected = Graph::from_snapshot(&document.graph);
            expected.overlay_facets(document.facets.clone()).unwrap();
            assert_eq!(
                encoded(migrated.graph()),
                encoded(&expected),
                "the first baseline is the graph the old host would have opened"
            );
            assert_eq!(
                migrated.projection_epoch, 8,
                "the epoch continues from the slot"
            );
            let sessions = MereSessions::new(backend.clone());
            assert_eq!(sessions.list().await.unwrap().len(), 1, "stored at once");
            assert_eq!(
                backend.get(HOST_SLOT).await.unwrap(),
                slot_bytes,
                "the old slot stays where it is"
            );

            let mut rewritten = document.clone();
            rewritten.graph = Graph::new().to_snapshot();
            rewritten.facets = NodeFacetStore::new();
            slots
                .save(HOST_SLOT, &rewritten)
                .await
                .expect("rewrite slot");
            let mut reopened = opened(&backend).await;
            assert_eq!(encoded(reopened.graph()), encoded(migrated.graph()));
            assert_eq!(sessions.list().await.unwrap().len(), 1);
            assert_eq!(reopened.projection_epoch, 9, "every open is a new epoch");

            let at = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
            reopened
                .graph_session
                .trash(author_of(&selected_persona(), GRAPHSHELL), at)
                .await
                .unwrap();
            let after_trash = opened(&backend).await;
            assert_eq!(after_trash.graph().node_count(), 0);
            assert!(!after_trash.was_reopened());
        });
    }

    #[test]
    fn invalid_resource_in_old_host_slot_does_not_start_a_partial_session() {
        pollster::block_on(async {
            let backend = MemoryBackend::new();
            let old =
                MereHost::fixture(MemoryBackend::new(), selected_persona(), fixture_handlers())
                    .unwrap();
            let mut document = PersistedMereHost {
                graph: old.graph().to_snapshot(),
                facets: old.graph().facets().clone(),
                projection_epoch: 7,
                placement: None,
            };
            document
                .graph
                .resources
                .push(mere::model::PersistedResourceRecord {
                    canonical_iri: "https://invalid.test/resource".into(),
                    facets: vec![mere::model::PersistedResourceFacet {
                        facet: "test.data".into(),
                        value_json: "invalid JSON".into(),
                    }],
                });
            let slots = JsonSlots::new(backend.clone());
            slots.save(HOST_SLOT, &document).await.unwrap();
            let bytes = backend.get(HOST_SLOT).await.unwrap();
            let result = MereHost::open(
                backend.clone(),
                selected_persona(),
                fixture_handlers(),
                access_context(),
            )
            .await;
            assert!(matches!(result, Err(MereHostError::InvalidSnapshot(_))));
            assert!(
                MereSessions::new(backend.clone())
                    .list()
                    .await
                    .unwrap()
                    .is_empty()
            );
            assert_eq!(
                backend.get(HOST_SLOT).await.unwrap(),
                bytes,
                "invalid source is retained"
            );
            document.graph.resources.pop();
            slots.save(HOST_SLOT, &document).await.unwrap();
            let restored = opened(&backend).await;
            assert_eq!(
                restored.graph().node_count(),
                old.graph().node_count(),
                "valid old slot remains readable"
            );
            assert_eq!(MereSessions::new(backend).list().await.unwrap().len(), 1);
        });
    }

    #[test]
    fn graphshell_s_own_edits_are_the_selected_persona_s_via_graphshell() {
        let host = MereHost::fixture(MemoryBackend::new(), selected_persona(), fixture_handlers())
            .expect("fixture");
        let author = Author::person(FIXTURE_PERSONA_ADDRESS).via(GRAPHSHELL);
        let journal = host.graph_session().journal();
        assert!(!journal.entries().is_empty());
        assert!(journal.entries().iter().all(|entry| entry.author == author));
    }

    fn node(n: u128, url: &str) -> CapturedDelta {
        CapturedDelta::ReplayAddNodeWithIdIfMissing {
            id: uuid::Uuid::from_u128(n).to_string(),
            url: url.to_string(),
            position: [0.0, 0.0],
        }
    }

    #[test]
    fn a_resident_opens_the_session_it_names_under_its_own_projection() {
        pollster::block_on(async {
            let backend = MemoryBackend::new();
            let sessions = MereSessions::new(backend.clone());
            let author = author_of(&selected_persona(), GRAPHSHELL);
            let at = |seconds| std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
            let mut older = sessions.begin(author.clone(), None);
            older
                .apply_now(author.clone(), vec![node(1, "https://older.test/")])
                .unwrap();
            older.flush(at(1_800_000_000)).await.unwrap();
            let mut newer = sessions.begin(author, None);
            newer.flush(at(1_800_000_001)).await.unwrap();

            let session = ProjectionSession("djinn.mere/v1/graph".into());
            let host = MereHost::open_session(
                backend,
                older.id(),
                selected_persona(),
                fixture_handlers(),
                access_context(),
            )
            .await
            .expect("open the named session")
            .with_projection_session(session.clone());
            assert_eq!(
                host.graph().node_count(),
                1,
                "the named session, not the latest"
            );
            assert_eq!(host.local_request().session, session);
        });
    }

    #[test]
    fn an_attached_application_edits_undoes_and_keeps_views_under_its_own_name() {
        pollster::block_on(async {
            let mut host =
                MereHost::fixture(MemoryBackend::new(), selected_persona(), fixture_handlers())
                    .expect("fixture");
            let before = host.graph().node_count();
            host.through("turnstone".into(), |host| {
                host.apply_edits(vec![node(7, "https://turnstone.test/")])
            })
            .expect("edit");
            assert_eq!(host.graph().node_count(), before + 1);
            assert_eq!(
                host.graph_session().changes().last().unwrap().author,
                Author::person(FIXTURE_PERSONA_ADDRESS).via("turnstone")
            );

            assert!(
                host.undo("knot-editor").await.unwrap().is_none(),
                "knot-editor has nothing of its own to undo"
            );
            assert!(host.undo("turnstone").await.unwrap().is_some());
            assert_eq!(
                host.graph().node_count(),
                before,
                "the undo takes the node back"
            );

            host.set_view("turnstone", "main", ViewIntent::default())
                .await
                .unwrap();
            let key = ViewKey::new("turnstone", "main").unwrap();
            assert!(host.graph_session().view(&key).is_some());
        });
    }

    #[test]
    fn a_resident_graph_shows_the_session_item_and_graphshell_s_does_not() {
        let mut own =
            MereHost::fixture(MemoryBackend::new(), selected_persona(), fixture_handlers())
                .expect("fixture");
        let request = own.local_request();
        let plain = own.snapshot(request).expect("snapshot");
        assert_eq!(
            plain.scene.active_items_in_order().len(),
            own.graph().node_count()
        );
        assert_eq!(own.session_instance(), None);

        let mut resident =
            MereHost::fixture(MemoryBackend::new(), selected_persona(), fixture_handlers())
                .expect("fixture")
                .with_session_item();
        let request = resident.local_request();
        let snapshot = resident.snapshot(request).expect("snapshot");
        let items = snapshot.scene.active_items_in_order();
        assert_eq!(items.len(), resident.graph().node_count() + 1);
        let instance = resident.session_instance().expect("the item is shown");
        let binding = snapshot
            .presentation
            .bindings
            .iter()
            .find(|binding| binding.instance == instance)
            .expect("the item is bound");
        let intents: Vec<String> = snapshot.presentation.offers[&binding.key][0]
            .semantics
            .actions
            .iter()
            .map(|action| action.intent.0.clone())
            .collect();
        assert_eq!(
            intents,
            [
                wire::APPLY_EDITS_INTENT,
                wire::UNDO_INTENT,
                wire::REDO_INTENT,
                wire::SET_VIEW_INTENT,
                wire::SET_ATTENTION_INTENT,
            ]
        );
    }
}

#[cfg(test)]
#[path = "mere_host_cursor_tests.rs"]
mod cursor_tests;

#[cfg(test)]
#[path = "mere_host_attention_tests.rs"]
mod attention_tests;
