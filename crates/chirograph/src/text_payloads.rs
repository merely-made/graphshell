use super::*;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeGlyphV1 {
    pub label: String,
    pub icon: Option<String>,
    pub color: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextEncoding {
    Utf8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditableTextV1 {
    pub address: String,
    pub media_type: String,
    pub encoding: TextEncoding,
    pub source: String,
    pub base_token: Vec<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_revision: Option<[u8; 32]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derived: Option<DerivedTextV1>,
    /// Last receipt for this target, disclosed only in the session which
    /// explicitly invoked the receipt-bearing operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip_receipt: Option<KnotClipReceiptV3>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DerivedTextV1 {
    pub source: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<DerivedCacheInfoV1>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DerivedCacheInfoV1 {
    pub effect: String,
    pub sources: Vec<String>,
    pub provider_version: String,
    pub policy_fingerprint: String,
    pub fetched_at_unix_ms: u64,
    pub source_revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveTextV1 {
    pub base_token: Vec<u8>,
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InsertKnotClipV1 {
    pub base_token: Vec<u8>,
    pub source_url: String,
    pub title: Option<String>,
    pub selector: Option<String>,
    pub knot_body: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum KnotClipSelectorV1 {
    TextQuote {
        artifact_role: KnotClipArtifactRoleV1,
        exact: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        prefix: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        suffix: Option<String>,
    },
    TextPosition {
        artifact_role: KnotClipArtifactRoleV1,
        start: u64,
        end: u64,
    },
    DomRange {
        artifact_role: KnotClipArtifactRoleV1,
        anchor_path: Vec<u32>,
        anchor_offset: u64,
        focus_path: Vec<u32>,
        focus_offset: u64,
        quote: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KnotClipArtifactRoleV1 {
    SourceResponse,
    ObservedRepresentation,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnotClipArtifactV1 {
    pub role: KnotClipArtifactRoleV1,
    pub media_type: String,
    pub canonical_uri: String,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnotClipFidelityV1 {
    pub class: String,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selector: Option<KnotClipSelectorV1>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnotClipObservedEdgeV1 {
    pub target: String,
    pub relation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InsertKnotClipV2 {
    pub base_token: Vec<u8>,
    pub source_url: String,
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selectors: Vec<KnotClipSelectorV1>,
    pub knot_body: String,
    pub artifacts: Vec<KnotClipArtifactV1>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fidelity: Vec<KnotClipFidelityV1>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub discovered_edges: Vec<KnotClipObservedEdgeV1>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnotEffectV1 {
    pub base_token: Vec<u8>,
    pub confirmed: bool,
}

/// Chirograph acceptance is not confirmation of either evidence write.
/// The caller must match the nonce, the disclosed address and the exact
/// installed source digest on the next snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InsertKnotClipV3 {
    pub call: [u8; 16],
    pub clip: InsertKnotClipV2,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KnotClipReceiptV3 {
    pub call: [u8; 16],
    pub revision: [u8; 32],
    pub citation_recorded: bool,
    pub continuity_recorded: bool,
}
