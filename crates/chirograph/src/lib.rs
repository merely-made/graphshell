use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use sceno::{InstanceId, Score};
use serde::{Deserialize, Serialize};

pub mod budget;
mod command_effect;
mod command_invocation;
mod presentation;
mod shared;
mod vocabulary;
pub use shared::{Offers, SharedActions, SharedOffer, SharedSemantics};
pub mod titulus;
pub use titulus::{
    ActionFormChoiceV1, ActionFormError, ActionFormFieldV1, ActionFormV1, CardValueV1, ContentHash,
    ContentReferenceError, PortableCardV1, PortableContentRefV1, Sha256NamedInformation,
};

pub use presentation::{PresentationValidationError, validate_presentation};
mod resume;
pub use resume::{
    Advance, DeltaRetention, ProjectionAck, RETAINED_DELTAS, ResumeReply, ResumeRequest, WireSize,
    keyframe_reply,
};
pub use scenotime::{EngineRevision, Revision, SceneDiff, SceneEpoch, SceneSnapshot};

pub mod envelope;
pub use envelope::{Envelope, EnvelopeError, EnvelopeIdentity, EnvelopeKind, Enveloped, Keyframe};
pub mod shelfmark;
pub mod wire;

mod capture;
pub use capture::{
    CaptureAuthorityV1, PROJECTION_CAPTURE_V2, PROJECTION_CAPTURE_VERSION, ProjectionCaptureError,
    ProjectionCaptureV1, ProjectionCaptureV2,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProtocolVersion {
    pub major: u16,
    pub minor: u16,
}

impl ProtocolVersion {
    pub const V1_1: Self = Self { major: 1, minor: 1 };
    pub const V1_2: Self = Self { major: 1, minor: 2 };
    pub const V1: Self = Self { major: 1, minor: 3 };
    pub const V1_4: Self = Self { major: 1, minor: 4 };
    pub fn common(self, other: Self) -> Option<Self> {
        (self.major == 1 && other.major == 1).then(|| Self {
            major: 1,
            minor: self.minor.min(other.minor).min(Self::V1_4.minor),
        })
    }
    pub fn supported(self) -> bool {
        self.common(self) == Some(self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ProjectionSession(pub String);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectionRequest {
    pub version: ProtocolVersion,
    pub session: ProjectionSession,
    pub score: Score,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectionOffer {
    pub label: String,
    pub request: ProjectionRequest,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EndpointDescriptor {
    pub label: String,
    pub projections: Vec<ProjectionOffer>,
}

#[derive(Hash, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PresentationCapability {
    NativeGlyph,
    PortableCard,
    Image,
    EditableText,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityProfile {
    pub capabilities: BTreeSet<PresentationCapability>,
}

impl CapabilityProfile {
    pub fn new(capabilities: impl IntoIterator<Item = PresentationCapability>) -> Self {
        Self {
            capabilities: capabilities.into_iter().collect(),
        }
    }

    pub fn supports(&self, capability: PresentationCapability) -> bool {
        self.capabilities.contains(&capability)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct PresentationKey(pub String);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct IntentReference(pub String);

#[derive(Hash, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum IntentEffect {
    Curation,
    DomainTruth,
    ExternalEffect,
}

#[derive(Hash, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionIcon {
    Named(String),
}

#[derive(Hash, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdvertisedAction {
    pub intent: IntentReference,
    pub label: String,
    pub explanation: String,
    pub payload_schema: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_form: Option<ActionFormV1>,
    pub effect: IntentEffect,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<ActionIcon>,
}

impl AdvertisedAction {
    pub fn compose_payload(
        &self,
        values: &BTreeMap<String, String>,
    ) -> Result<Vec<u8>, ActionFormError> {
        match &self.input_form {
            Some(form) => form.compose_payload(&self.payload_schema, values),
            None if values.is_empty() => Ok(Vec::new()),
            None => Err(ActionFormError::NoInputForm),
        }
    }
}

#[derive(Hash, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SemanticRole {
    Graphic,
    Article,
    Image,
}

#[derive(Hash, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoundsRelationship {
    FillFootprint,
    FitWithinFootprint,
    IntrinsicWithinFootprint,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresentationSemantics {
    pub label: String,
    pub role: SemanticRole,
    pub bounds: BoundsRelationship,
    pub actions: Vec<AdvertisedAction>,
}

#[derive(Hash, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum PresentationCodec {
    NativeGlyphV1,
    PortableCardV1,
    ImageV1 { mime_type: String },
    EditableTextV1,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresentationOffer {
    pub codec: PresentationCodec,
    pub resource: ContentHash,
    pub byte_size: u64,
    pub requires: PresentationCapability,
    pub semantics: PresentationSemantics,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresentationBinding {
    pub instance: InstanceId,
    pub key: PresentationKey,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresentationManifest {
    pub bindings: Vec<PresentationBinding>,
    pub offers: Offers,
}

impl PresentationManifest {
    pub fn offers_for(&self, instance: InstanceId) -> Option<&[SharedOffer]> {
        let key = &self
            .bindings
            .iter()
            .find(|binding| binding.instance == instance)?
            .key;
        self.offers.get(key).map(Vec::as_slice)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectionSnapshot {
    pub version: ProtocolVersion,
    pub session: ProjectionSession,
    pub scene: SceneSnapshot,
    #[serde(default)]
    pub presentation: PresentationManifest,
    #[serde(default)]
    pub cache_policy: CachePolicy,
}

pub const LIVE_VIEW_REFERENCE_SCHEMA: &str = "mere.live-view-reference/v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LiveViewReferenceV1 {
    pub schema: String,
    pub record: String,
}

impl LiveViewReferenceV1 {
    pub fn new(record: impl Into<String>) -> Self {
        Self {
            schema: LIVE_VIEW_REFERENCE_SCHEMA.to_string(),
            record: record.into(),
        }
    }

    pub fn validate(&self) -> Result<(), LiveViewReferenceError> {
        if self.schema != LIVE_VIEW_REFERENCE_SCHEMA {
            return Err(LiveViewReferenceError::UnsupportedSchema {
                found: self.schema.clone(),
            });
        }
        if self.record.trim().is_empty() {
            return Err(LiveViewReferenceError::MissingRecord);
        }
        if !is_opaque_live_view_reference(&self.record) {
            return Err(LiveViewReferenceError::InvalidOpaqueReference);
        }
        Ok(())
    }

    pub fn encode(&self) -> Result<Vec<u8>, LiveViewReferenceError> {
        self.validate()?;
        crate::wire::encode(self).map_err(|error| LiveViewReferenceError::Encode(error.to_string()))
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, LiveViewReferenceError> {
        let reference = crate::wire::decode::<Self>(bytes)
            .map_err(|error| LiveViewReferenceError::Decode(error.to_string()))?;
        reference.validate()?;
        Ok(reference)
    }
}

fn is_opaque_live_view_reference(reference: &str) -> bool {
    let Some((scheme, identifier)) = reference.split_once(':') else {
        return false;
    };
    !scheme.is_empty()
        && !identifier.is_empty()
        && reference.len() <= 256
        && scheme
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && identifier
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveViewReferenceError {
    UnsupportedSchema { found: String },
    MissingRecord,
    InvalidOpaqueReference,
    Decode(String),
    Encode(String),
}

impl fmt::Display for LiveViewReferenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSchema { found } => {
                write!(
                    formatter,
                    "unsupported live-view reference schema {found:?}"
                )
            },
            Self::MissingRecord => write!(formatter, "live-view record reference is missing"),
            Self::InvalidOpaqueReference => write!(
                formatter,
                "live-view record reference must be an opaque scheme:identifier value"
            ),
            Self::Decode(error) => {
                write!(formatter, "could not decode live-view reference: {error}")
            },
            Self::Encode(error) => {
                write!(formatter, "could not encode live-view reference: {error}")
            },
        }
    }
}

impl std::error::Error for LiveViewReferenceError {}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum PresentationChange {
    Bind(PresentationBinding),
    Unbind {
        instance: InstanceId,
    },
    ReplaceOffers {
        key: PresentationKey,
        offers: Vec<SharedOffer>,
    },
    RemoveOffers {
        key: PresentationKey,
    },
    InvalidateResource {
        resource: ContentHash,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectionDiff {
    pub version: ProtocolVersion,
    pub session: ProjectionSession,
    pub scene: SceneDiff,
    pub presentation: Vec<PresentationChange>,
    pub status: Option<SessionStatus>,
}

pub const MAX_RESOURCE_CHUNK_BYTES: u32 = 512 * 1024;

#[derive(Clone, Debug, Default)]
pub struct ResourceAssembly {
    bytes: Vec<u8>,
}

fn base64_encode(bytes: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(text).ok()
}

pub const EDITABLE_TEXT_SAVE_INTENT: &str = "graphshell.editable-text.save";
pub const EDITABLE_TEXT_SAVE_SCHEMA: &str = "graphshell.editable-text.save/v1";

pub const KNOT_CLIP_INSERT_INTENT: &str = "knot.clip.insert";
pub const KNOT_CLIP_INSERT_SCHEMA: &str = "knot.clip.insert/v1";

pub const KNOT_CLIP_INSERT_SCHEMA_V2: &str = "knot.clip.insert/v2";
pub const KNOT_CLIP_RECEIPT_INTENT: &str = "knot.clip.insert-with-receipt";
pub const KNOT_CLIP_INSERT_SCHEMA_V3: &str = "knot.clip.insert/v3";

pub const KNOT_TRANSCLUSION_RESOLVE_INTENT: &str = "knot.transclusion.resolve";
pub const KNOT_TRANSCLUSION_RESOLVE_SCHEMA: &str = "knot.transclusion.resolve/v1";
pub const KNOT_BLOCK_RUN_INTENT: &str = "knot.block.run";
pub const KNOT_BLOCK_RUN_SCHEMA: &str = "knot.block.run/v1";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntentInvocation {
    pub session: ProjectionSession,
    pub target: InstanceId,
    pub observed_epoch: SceneEpoch,
    pub observed_revision: Revision,
    pub intent: String,
    pub payload: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum IntentResult {
    Accepted,
    Rejected {
        reason: String,
    },
    Stale {
        current_epoch: SceneEpoch,
        current_revision: Revision,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        current_engine_revision: Option<EngineRevision>,
    },
}

impl IntentResult {
    pub const fn stale(current_epoch: SceneEpoch, current_revision: Revision) -> Self {
        Self::Stale {
            current_epoch,
            current_revision,
            current_engine_revision: None,
        }
    }

    pub fn stale_at_engine(
        current_epoch: SceneEpoch,
        current_revision: Revision,
        current_engine_revision: Option<EngineRevision>,
    ) -> Self {
        Self::Stale {
            current_epoch,
            current_revision,
            current_engine_revision,
        }
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[path = "resources.rs"]
mod resources;

pub use resources::{
    AssemblyError, CachePolicy, CacheRetention, ResourceChunkRequest, ResourceChunkResponse,
    ResourceRequest, ResourceResponse,
};

#[path = "text_payloads.rs"]
mod text_payloads;

pub use text_payloads::{
    DerivedCacheInfoV1, DerivedTextV1, EditableTextV1, InsertKnotClipV1, InsertKnotClipV2,
    InsertKnotClipV3, KnotClipArtifactRoleV1, KnotClipArtifactV1, KnotClipFidelityV1,
    KnotClipObservedEdgeV1, KnotClipReceiptV3, KnotClipSelectorV1, KnotEffectV1, NativeGlyphV1,
    SaveTextV1, TextEncoding,
};

#[path = "retained.rs"]
mod retained;

pub use retained::{
    KEEP_ENABLED_INTENT, KeepEnabledV1, RETAINED_PAGES_CEILING, RETAINED_PAGES_DEFAULT,
    RetainedKeeping, RetainedLinkWire, RetainedPageWire, RetainedPagesLimits, RetainedPagesRequest,
    RetainedPagesResponse, RetainedTruncation, RetainedUnretainedWire, RetainedVersionWire,
};

#[path = "query.rs"]
mod query;

pub use query::{
    MAX_QUERY_PAGE_BYTES, MAX_QUERY_TEXT_BYTES, PreparedQueryResult, QueryAssembly, QueryDelivery,
    QueryFragment, QueryPageError, QueryRequest, QueryResponse, QueryRow, QueryStep, QueryTransfer,
};

#[path = "carrier.rs"]
mod carrier;

pub use carrier::{
    Carrier, CarrierError, CarrierFailure, CarrierNotice, CarrierOutput, CarrierRequest,
    CarrierRequestBody, CarrierResponse, CarrierResponseBody, FailureKind, SessionOpen,
    SessionOpened, SessionStatus,
};

pub mod document;

#[path = "selections.rs"]
mod selections;

pub use selections::{
    CoordinatedSelection, Selection, SelectionClause, SelectionResolution, SelectionRole,
    SelectionTarget,
};
