use std::collections::BTreeMap;

use rkyv::{Archive, Deserialize, Serialize};

use crate::types::{ImageRef, ImageRole};

pub use crate::persistence_fields::{
    PersistedCoupling, PersistedCouplingResponse, PersistedField, PersistedFieldExtent,
    PersistedFieldLifecycle, PersistedNodeSelector,
};

pub use crate::graph::traversal::{
    EdgeMetrics as PersistedTraversalMetrics, NavigationTrigger as PersistedNavigationTrigger,
    Traversal as PersistedTraversalRecord, TraversalData as PersistedTraversalEdgeData,
};
pub use crate::persistence_surface_edge::{EdgeRecord, PersistedSurfaceEdge};
pub(crate) use mere::model::{
    PersistedEdge, PersistedResourceFacet, PersistedResourceRecord, PersistedSemanticStatement,
};
#[cfg(test)]
pub(crate) use mere::model::PersistedSemanticEdgeData;

use crate::graph::SharedNavigationMemory;
use crate::types::{
    FrameLayoutHint, ImportRecord, NodeClassification, NodeDerivation, NodeImportProvenance,
    NodeProperty, NodeTagPresentationState,
};

#[derive(
    Archive,
    Serialize,
    Deserialize,
    Clone,
    Copy,
    Debug,
    PartialEq,
    Default,
    serde::Serialize,
    serde::Deserialize,
)]
#[rkyv(derive(Debug, PartialEq))]
pub enum PersistedAddressKind {
    #[default]
    Http,
    File,
    Data,
    GraphshellClip,
    Directory,
    Unknown,
}

#[derive(
    Archive, Serialize, Deserialize, Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize,
)]
#[rkyv(derive(Debug, PartialEq))]
pub enum PersistedAddress {
    Http(String),
    File(String),
    Data(String),
    Clip(String),
    Directory(String),
    Custom(String),
}

impl Default for PersistedAddress {
    fn default() -> Self {
        PersistedAddress::Custom(String::new())
    }
}

impl PersistedAddress {
    pub fn as_url_str(&self) -> &str {
        match self {
            PersistedAddress::Http(s)
            | PersistedAddress::File(s)
            | PersistedAddress::Data(s)
            | PersistedAddress::Clip(s)
            | PersistedAddress::Directory(s)
            | PersistedAddress::Custom(s) => s.as_str(),
        }
    }
}

impl ArchivedPersistedAddress {
    pub fn as_url_str(&self) -> &str {
        match self {
            ArchivedPersistedAddress::Http(s)
            | ArchivedPersistedAddress::File(s)
            | ArchivedPersistedAddress::Data(s)
            | ArchivedPersistedAddress::Clip(s)
            | ArchivedPersistedAddress::Directory(s)
            | ArchivedPersistedAddress::Custom(s) => s.as_str(),
        }
    }
}

#[derive(Archive, Serialize, Deserialize, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PersistedNodeSessionState {
    pub scroll_x: Option<f32>,
    pub scroll_y: Option<f32>,
    pub form_draft: Option<String>,
    #[serde(default)]
    pub last_visited_ms: Option<u64>,
}

#[derive(Archive, Serialize, Deserialize, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PersistedNode {
    pub node_id: String,

    #[serde(default)]
    pub address: PersistedAddress,

    #[serde(default)]
    pub url: String,

    #[serde(default)]
    pub cached_host: Option<String>,
    pub title: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub tag_presentation: NodeTagPresentationState,
    #[serde(default)]
    pub import_provenance: Vec<NodeImportProvenance>,
    pub is_pinned: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub images: BTreeMap<ImageRole, ImageRef>,

    #[serde(default, skip_serializing, rename = "thumbnail_png")]
    pub legacy_thumbnail_png: Option<Vec<u8>>,
    #[serde(default, skip_serializing, rename = "thumbnail_width")]
    pub legacy_thumbnail_width: u32,
    #[serde(default, skip_serializing, rename = "thumbnail_height")]
    pub legacy_thumbnail_height: u32,
    #[serde(default, skip_serializing, rename = "favicon_rgba")]
    pub legacy_favicon_rgba: Option<Vec<u8>>,
    #[serde(default, skip_serializing, rename = "favicon_width")]
    pub legacy_favicon_width: u32,
    #[serde(default, skip_serializing, rename = "favicon_height")]
    pub legacy_favicon_height: u32,
    pub session_state: Option<PersistedNodeSessionState>,
    pub mime_hint: Option<String>,
    #[serde(default)]
    pub classifications: Vec<NodeClassification>,
    #[serde(default)]
    pub frame_layout_hints: Vec<FrameLayoutHint>,
    #[serde(default)]
    pub frame_split_offer_suppressed: bool,
    #[serde(default)]
    pub properties: Vec<NodeProperty>,
    #[serde(default)]
    pub derivations: Vec<NodeDerivation>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub last_session_visited: u64,
    #[serde(default)]
    pub nested: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_hash: Option<String>,
}

#[derive(
    Archive,
    Serialize,
    Deserialize,
    Clone,
    Debug,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
)]
pub struct PersistedShownResource {
    pub surface_id: String,
    pub resource_id: String,
}

#[derive(Archive, Serialize, Deserialize, Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct GraphSnapshot {
    pub nodes: Vec<PersistedNode>,
    pub edges: Vec<PersistedSurfaceEdge>,
    pub import_records: Vec<ImportRecord>,
    pub timestamp_secs: u64,
    #[serde(default)]
    pub fields: Vec<PersistedField>,
    #[serde(default)]
    pub couplings: Vec<PersistedCoupling>,
    #[serde(default)]
    pub navigation: SharedNavigationMemory,
    #[serde(default)]
    pub resources: Vec<PersistedResourceRecord>,
    #[serde(default)]
    pub resource_edges: Vec<PersistedEdge>,
    #[serde(default)]
    pub shown_resources: Vec<PersistedShownResource>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub assertion_schema: u32,
}

fn is_zero_u32(value: &u32) -> bool {
    *value == 0
}

impl GraphSnapshot {
    pub fn legacy_image_count(&self) -> usize {
        self.nodes
            .iter()
            .filter(|n| n.legacy_thumbnail_png.is_some() || n.legacy_favicon_rgba.is_some())
            .count()
    }

    pub fn legacy_node_facet_count(&self) -> usize {
        self.nodes
            .iter()
            .filter(|node| {
                node.is_pinned
                    || !node.frame_layout_hints.is_empty()
                    || node.frame_split_offer_suppressed
                    || node.tag_presentation != NodeTagPresentationState::default()
                    || !node.import_provenance.is_empty()
                    || !node.classifications.is_empty()
                    || !node.properties.is_empty()
                    || !node.derivations.is_empty()
                    || node.last_session_visited != 0
                    || node
                        .session_state
                        .as_ref()
                        .is_some_and(|state| state.last_visited_ms.is_some())
            })
            .count()
    }
}

#[derive(
    Archive,
    Serialize,
    Deserialize,
    Clone,
    Debug,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
)]
#[rkyv(derive(Debug))]
pub enum NodeAuditEventKind {
    TitleChanged { new_title: String },
    Tagged { tag: String },
    Untagged { tag: String },
    Pinned,
    Unpinned,
    UrlChanged { new_url: String },
    ActionRecorded { action: String, detail: String },
    Tombstoned,
    Restored,
}
