use serde::{Serialize, de::DeserializeOwned};
use uuid::Uuid;

use super::snapshot::ResourceSnapshotError;
use super::{Graph, NodeKey};
use crate::types::{NodeClassification, NodeProperty, NodeTagPresentationState};

pub const ARRANGEMENT_PIN: &str = "arrangement.pin";
pub const ARRANGEMENT_FRAME_LAYOUT: &str = "arrangement.frame-layout";
pub const ARRANGEMENT_SPLIT_OFFER_SUPPRESSED: &str = "arrangement.split-offer-suppressed";
pub const PRESENTATION_TAGS: &str = "presentation.tags";
pub const VISIT_HISTORY: &str = "visit.history";
pub const PROVENANCE_IMPORT: &str = "provenance.import";
pub const PROVENANCE_DERIVATIONS: &str = "provenance.derivations";
pub const SEMANTIC_CLASSIFICATIONS: &str = "semantic.classifications";
pub const SEMANTIC_PROPERTIES: &str = "semantic.properties";

pub type NodeFacetStore = periplus::FacetStore<Uuid>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
pub struct VisitHistoryFacet {
    #[serde(default)]
    pub last_visited_ms: Option<u64>,
    #[serde(default)]
    pub last_session_visited: u64,
}

impl Graph {
    pub fn facets(&self) -> &NodeFacetStore {
        &self.facets
    }

    pub(crate) fn facets_mut(&mut self) -> &mut NodeFacetStore {
        self.bump_visit_revision();
        self.clear_handle_index();
        &mut self.facets
    }

    pub fn install_facets(&mut self, facets: NodeFacetStore) -> Result<(), ResourceSnapshotError> {
        let previous = std::mem::replace(&mut self.facets, facets);
        self.clear_handle_index();
        if let Err(error) = self.validate_active_resource_assertion_handles() {
            self.facets = previous;
            return Err(ResourceSnapshotError::InvalidFacets(error));
        }
        self.bump_visit_revision();
        Ok(())
    }

    pub fn overlay_facets(&mut self, facets: NodeFacetStore) -> Result<(), ResourceSnapshotError> {
        let mut merged = self.facets.clone();
        merged.overlay(facets);
        self.install_facets(merged)
    }

    pub(crate) fn node_facet<T: DeserializeOwned>(
        &self,
        key: NodeKey,
        facet: &'static str,
    ) -> Option<T> {
        let node = self.inner.node(key)?;
        let value = self.facets.get(&node.id, &periplus::FacetId::new(facet))?;
        T::deserialize(value).ok()
    }

    pub(crate) fn node_facet_or_default<T: DeserializeOwned + Default>(
        &self,
        key: NodeKey,
        facet: &'static str,
    ) -> T {
        self.node_facet(key, facet).unwrap_or_default()
    }

    pub(crate) fn set_node_facet<T: Serialize>(
        &mut self,
        key: NodeKey,
        facet: &'static str,
        value: &T,
    ) -> bool {
        let Some(node_id) = self.inner.node(key).map(|node| node.id) else {
            return false;
        };
        let facet_id = periplus::FacetId::new(facet);
        let value = serde_json::to_value(value).expect("kernel facet must serialize");
        if self.facets.get(&node_id, &facet_id) == Some(&value) {
            return false;
        }
        self.facets
            .set(node_id, facet_id, value, &periplus::AcceptAll)
            .expect("AcceptAll cannot reject a kernel facet");
        self.note_surface_literals(node_id);
        if facet == VISIT_HISTORY {
            self.bump_visit_revision();
        }
        true
    }

    pub(crate) fn remove_facets_for_node(&mut self, node_id: Uuid) {
        self.facets.remove_node(&node_id);
    }
}

impl Graph {
    pub fn insert_node_tags(&mut self, key: NodeKey, tags: Vec<String>) -> bool {
        let mut changed = false;
        for tag in tags {
            changed |= self.insert_shown_tag(key, tag);
        }
        changed
    }

    pub fn append_node_properties(&mut self, key: NodeKey, incoming: Vec<NodeProperty>) -> bool {
        self.append_shown_properties(key, incoming)
    }

    pub fn add_node_classifications(
        &mut self,
        key: NodeKey,
        incoming: Vec<NodeClassification>,
    ) -> bool {
        self.add_shown_classifications(key, incoming)
    }
}
