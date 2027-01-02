use std::collections::BTreeMap;

use chirograph::{
    ActionFormChoiceV1, ActionFormFieldV1, ActionFormV1, AdvertisedAction, BoundsRelationship,
    CachePolicy, CarrierNotice, ContentHash, EndpointDescriptor, IntentEffect, IntentInvocation,
    IntentReference, IntentResult, PresentationBinding, PresentationCapability, PresentationChange,
    PresentationCodec, PresentationKey, PresentationManifest, PresentationOffer,
    PresentationSemantics, ProjectionAck, ProjectionDiff, ProjectionOffer, ProjectionRequest,
    ProjectionSession, ProjectionSnapshot, ProtocolVersion, ResourceRequest, ResourceResponse,
    ResumeReply, ResumeRequest, SemanticRole, SessionStatus,
};
use graphshell_endpoint::{
    IntentSink, PresentationSource, ProjectionCatalog, ProjectionNoticeSource, ProjectionSource,
    ResumableProjectionSource,
};
use sceno::{
    Arrangement, Footprint, InstanceId, ProjectedItem, Representation, Scene, Score, Size2,
    SourceIx, SourceRef, Transform2,
};
use scenotime::{Revision, SceneDiff, SceneEpoch, SceneOp, SceneSnapshot};

pub const ADMITTED_INTENT: &str = "mere.graphshell/live-fixture/append";
pub const REFUSED_INTENT: &str = "mere.graphshell/live-fixture/forbidden";

pub const COLOURED_INTENT: &str = "mere.graphshell/live-fixture/append-coloured";
pub const COLOURS: [(&str, &str); 3] = [("red", "Red"), ("blue", "Blue"), ("gold", "Gold")];

pub const SESSION: &str = "live.graphshell/board";

const EPOCH: SceneEpoch = SceneEpoch(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveEndpointError {
    WrongSession,
    NoSuchResource,
}

impl std::fmt::Display for LiveEndpointError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LiveEndpointError::WrongSession => write!(f, "request names another session"),
            LiveEndpointError::NoSuchResource => write!(f, "no such resource"),
        }
    }
}

pub struct LiveEndpoint {
    session: ProjectionSession,
    scene: Scene,
    revision: Revision,
    history: Vec<ProjectionDiff>,
    resources: BTreeMap<ContentHash, Vec<u8>>,
    labels: Vec<String>,
    pending_notice: Option<CarrierNotice>,
}

impl LiveEndpoint {
    pub fn new() -> Self {
        let session = ProjectionSession(SESSION.into());
        let mut scene = Scene::new();
        let source = scene.intern_source(SourceRef::new("live.graphshell", "card:0"));
        scene.items.push(card(source, 0.0));
        let mut resources = BTreeMap::new();
        let label = card_label(0, None);
        let bytes = label.clone().into_bytes();
        resources.insert(ContentHash::of(&bytes), bytes);
        Self {
            session,
            scene,
            revision: Revision(1),
            history: Vec::new(),
            resources,
            labels: vec![label],
            pending_notice: None,
        }
    }

    pub fn request(&self) -> ProjectionRequest {
        ProjectionRequest {
            version: ProtocolVersion::V1,
            session: self.session.clone(),
            score: Score::new(Arrangement::Spiral(Default::default())),
        }
    }

    pub fn current_revision(&self) -> Revision {
        self.revision
    }

    pub fn session(&self) -> &ProjectionSession {
        &self.session
    }

    fn actions() -> Vec<AdvertisedAction> {
        vec![
            AdvertisedAction {
                intent: IntentReference(ADMITTED_INTENT.into()),
                label: "Append a card".into(),
                explanation: "Adds one card and advances the revision.".into(),
                payload_schema: "mere.graphshell/live-fixture/append/v1".into(),
                input_form: None,
                effect: IntentEffect::Curation,
                icon: Some(chirograph::ActionIcon::Named("action".into())),
            },
            AdvertisedAction {
                intent: IntentReference(REFUSED_INTENT.into()),
                label: "Forbidden action".into(),
                explanation: "Advertised and always refused, so a refusal is observable.".into(),
                payload_schema: "mere.graphshell/live-fixture/forbidden/v1".into(),
                input_form: None,
                effect: IntentEffect::Curation,
                icon: None,
            },
            AdvertisedAction {
                intent: IntentReference(COLOURED_INTENT.into()),
                label: "Append a coloured card".into(),
                explanation: "Adds one card in the colour you choose.".into(),
                payload_schema: "mere.graphshell/live-fixture/append-coloured/v1".into(),
                input_form: Some(
                    ActionFormV1::new("mere.graphshell/live-fixture/append-coloured/v1")
                        .with_field(ActionFormFieldV1::choice(
                            "colour",
                            "Colour",
                            COLOURS
                                .iter()
                                .map(|(value, label)| ActionFormChoiceV1::new(*value, *label)),
                        )),
                ),
                effect: IntentEffect::Curation,
                icon: None,
            },
        ]
    }

    fn manifest(&self) -> PresentationManifest {
        let mut manifest = PresentationManifest::default();
        for index in 0..self.card_count() {
            let key = PresentationKey(format!("live:{index}"));
            manifest.bindings.push(PresentationBinding {
                instance: InstanceId(index),
                key: key.clone(),
            });
            manifest
                .offers
                .insert(key, vec![offer(&self.labels[index as usize])]);
        }
        manifest
    }

    fn card_count(&self) -> u32 {
        u32::try_from(self.scene.items.len()).expect("a fixture never grows past u32")
    }
}

fn card(source: SourceIx, x: f32) -> ProjectedItem {
    ProjectedItem {
        source,
        space: Scene::WORLD,
        transform: Transform2::translation(x, 0.0),
        footprint: Footprint::Rect {
            size: Size2::new(120.0, 80.0),
        },
        representation: Representation::Card,
        layer: 0,
        visible: true,
        hit: None,
        channels: Vec::new(),
    }
}

fn card_label(index: u32, colour: Option<&str>) -> String {
    match colour {
        Some(colour) => format!("Card {index} · {colour}"),
        None => format!("Card {index}"),
    }
}

fn offer(label: &str) -> PresentationOffer {
    let bytes = label.as_bytes().to_vec();
    PresentationOffer {
        codec: PresentationCodec::NativeGlyphV1,
        resource: ContentHash::of(&bytes),
        byte_size: bytes.len() as u64,
        requires: PresentationCapability::NativeGlyph,
        semantics: PresentationSemantics {
            label: label.to_string(),
            role: SemanticRole::Graphic,
            bounds: BoundsRelationship::FitWithinFootprint,
            actions: LiveEndpoint::actions(),
        },
    }
}

impl Default for LiveEndpoint {
    fn default() -> Self {
        Self::new()
    }
}

impl ProjectionCatalog for LiveEndpoint {
    fn describe(&self) -> EndpointDescriptor {
        EndpointDescriptor {
            label: "graphshell live fixture".to_string(),
            projections: vec![ProjectionOffer {
                label: "C4 live board".to_string(),
                request: self.request(),
            }],
        }
    }
}

impl ProjectionSource for LiveEndpoint {
    type Error = LiveEndpointError;

    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, Self::Error> {
        if request.session != self.session
            || request.version.common(ProtocolVersion::V1) != Some(request.version)
        {
            return Err(LiveEndpointError::WrongSession);
        }
        Ok(ProjectionSnapshot {
            version: request.version,
            session: self.session.clone(),
            scene: SceneSnapshot::from_dense(EPOCH, self.revision, self.scene.clone())
                .expect("the live fixture scene is always valid"),
            presentation: self.manifest(),
            cache_policy: CachePolicy::default(),
        })
    }
}

impl PresentationSource for LiveEndpoint {
    type Error = LiveEndpointError;

    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, Self::Error> {
        if request.session != self.session {
            return Err(LiveEndpointError::WrongSession);
        }
        let bytes = self
            .resources
            .get(&request.resource)
            .ok_or(LiveEndpointError::NoSuchResource)?
            .clone();
        Ok(ResourceResponse {
            session: self.session.clone(),
            resource: request.resource,
            bytes,
        })
    }
}

impl ResumableProjectionSource for LiveEndpoint {
    type Error = LiveEndpointError;

    fn resume(&mut self, request: ResumeRequest) -> Result<ResumeReply, Self::Error> {
        self.resume_at(request, ProtocolVersion::V1)
    }

    fn resume_at(
        &mut self,
        request: ResumeRequest,
        version: ProtocolVersion,
    ) -> Result<ResumeReply, Self::Error> {
        if request.session != self.session || version.common(ProtocolVersion::V1) != Some(version) {
            return Err(LiveEndpointError::WrongSession);
        }
        if request.epoch != EPOCH {
            return Ok(ResumeReply::Snapshot(Box::new(self.snapshot(
                ProjectionRequest {
                    version,
                    ..self.request()
                },
            )?)));
        }
        if request.revision == self.revision {
            return Ok(ResumeReply::Current(ProjectionAck {
                session: self.session.clone(),
                epoch: EPOCH,
                revision: self.revision,
            }));
        }
        let diffs: Vec<ProjectionDiff> = self
            .history
            .iter()
            .filter(|diff| diff.scene.base >= request.revision)
            .map(|diff| ProjectionDiff {
                version,
                ..diff.clone()
            })
            .collect();
        if diffs.is_empty() || diffs[0].scene.base != request.revision {
            return Ok(ResumeReply::Snapshot(Box::new(self.snapshot(
                ProjectionRequest {
                    version,
                    ..self.request()
                },
            )?)));
        }
        Ok(ResumeReply::Diffs(diffs))
    }
}

impl ProjectionNoticeSource for LiveEndpoint {
    type Error = LiveEndpointError;

    fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, Self::Error> {
        Ok(self.pending_notice.take())
    }
}

impl IntentSink for LiveEndpoint {
    type Error = LiveEndpointError;

    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, Self::Error> {
        if intent.session != self.session {
            return Err(LiveEndpointError::WrongSession);
        }
        if intent.observed_epoch != EPOCH || intent.observed_revision != self.revision {
            return Ok(IntentResult::stale(EPOCH, self.revision));
        }
        if intent.intent == REFUSED_INTENT {
            return Ok(IntentResult::Rejected {
                reason: "this endpoint advertises the action and refuses it".into(),
            });
        }
        if intent.intent == COLOURED_INTENT {
            let colour = chirograph::wire::decode::<serde_json::Value>(&intent.payload)
                .ok()
                .and_then(|payload| payload.get("colour")?.as_str().map(str::to_string));
            let Some(label) = colour.as_deref().and_then(|colour| {
                COLOURS
                    .iter()
                    .find(|(value, _)| *value == colour)
                    .map(|(_, label)| *label)
            }) else {
                return Ok(IntentResult::Rejected {
                    reason: "the coloured card needs one of the offered colours".into(),
                });
            };
            self.append_titled(Some(label));
            return Ok(IntentResult::Accepted);
        }
        if intent.intent != ADMITTED_INTENT {
            return Ok(IntentResult::Rejected {
                reason: format!("unknown intent {}", intent.intent),
            });
        }
        self.append();
        Ok(IntentResult::Accepted)
    }
}

impl LiveEndpoint {
    pub fn append(&mut self) -> Revision {
        self.append_titled(None)
    }

    fn append_titled(&mut self, colour: Option<&str>) -> Revision {
        let index = self.card_count();
        let source = self
            .scene
            .intern_source(SourceRef::new("live.graphshell", "card:0"));
        let value = card(source, f32::from(u16::try_from(index).unwrap_or(0)) * 140.0);
        self.scene.items.push(value.clone());

        let base = self.revision;
        self.revision = Revision(self.revision.0 + 1);
        let label = card_label(index, colour);
        let bytes = label.clone().into_bytes();
        self.resources.insert(ContentHash::of(&bytes), bytes);
        self.labels.push(label.clone());

        let key = PresentationKey(format!("live:{index}"));
        self.history.push(ProjectionDiff {
            version: ProtocolVersion::V1,
            session: self.session.clone(),
            scene: SceneDiff {
                base_engine: None,
                engine_revision: None,
                epoch: EPOCH,
                base,
                revision: self.revision,
                operations: vec![SceneOp::AddItem {
                    index: InstanceId(index),
                    value,
                    order: -1,
                }],
            },
            presentation: vec![
                PresentationChange::Bind(PresentationBinding {
                    instance: InstanceId(index),
                    key: key.clone(),
                }),
                PresentationChange::ReplaceOffers {
                    key,
                    offers: vec![offer(&label).into()],
                },
            ],
            status: Some(SessionStatus::Live),
        });
        self.pending_notice = Some(CarrierNotice {
            session: self.session.clone(),
            epoch: EPOCH,
            revision: self.revision,
        });
        self.revision
    }
}

#[derive(Clone)]
pub struct SharedLiveEndpoint(std::sync::Arc<std::sync::Mutex<LiveEndpoint>>);

impl SharedLiveEndpoint {
    pub fn new(endpoint: LiveEndpoint) -> Self {
        Self(std::sync::Arc::new(std::sync::Mutex::new(endpoint)))
    }

    pub fn with<R>(&self, f: impl FnOnce(&mut LiveEndpoint) -> R) -> R {
        let mut guard = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        f(&mut guard)
    }
}

impl ProjectionCatalog for SharedLiveEndpoint {
    fn describe(&self) -> EndpointDescriptor {
        self.with(|endpoint| endpoint.describe())
    }
}

impl ProjectionSource for SharedLiveEndpoint {
    type Error = LiveEndpointError;

    fn snapshot(&mut self, request: ProjectionRequest) -> Result<ProjectionSnapshot, Self::Error> {
        self.with(|endpoint| endpoint.snapshot(request))
    }
}

impl PresentationSource for SharedLiveEndpoint {
    type Error = LiveEndpointError;

    fn resource(&mut self, request: ResourceRequest) -> Result<ResourceResponse, Self::Error> {
        self.with(|endpoint| endpoint.resource(request))
    }
}

impl ResumableProjectionSource for SharedLiveEndpoint {
    type Error = LiveEndpointError;

    fn resume(&mut self, request: ResumeRequest) -> Result<ResumeReply, Self::Error> {
        self.with(|endpoint| endpoint.resume(request))
    }

    fn resume_at(
        &mut self,
        request: ResumeRequest,
        version: ProtocolVersion,
    ) -> Result<ResumeReply, Self::Error> {
        self.with(|endpoint| endpoint.resume_at(request, version))
    }
}

impl ProjectionNoticeSource for SharedLiveEndpoint {
    type Error = LiveEndpointError;

    fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, Self::Error> {
        self.with(|endpoint| endpoint.poll_notice())
    }
}

impl IntentSink for SharedLiveEndpoint {
    type Error = LiveEndpointError;

    fn invoke(&mut self, intent: IntentInvocation) -> Result<IntentResult, Self::Error> {
        self.with(|endpoint| endpoint.invoke(intent))
    }
}

#[cfg(test)]
mod tests;
