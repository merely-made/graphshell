use serde::{Serialize, de::DeserializeOwned};
use uuid::Uuid;

use super::snapshot::ResourceSnapshotError;
use super::{Graph, NodeKey};

pub const ARRANGEMENT_PIN: &str = "arrangement.pin";
pub const ARRANGEMENT_FRAME_LAYOUT: &str = "arrangement.frame-layout";
pub const ARRANGEMENT_SPLIT_OFFER_SUPPRESSED: &str = "arrangement.split-offer-suppressed";
pub const PRESENTATION_TAGS: &str = "presentation.tags";
pub const VISIT_HISTORY: &str = "visit.history";
pub const PROVENANCE_IMPORT: &str = "provenance.import";
pub const PROVENANCE_DERIVATIONS: &str = "provenance.derivations";
pub const SEMANTIC_CLASSIFICATIONS: &str = "semantic.classifications";
pub const SEMANTIC_PROPERTIES: &str = "semantic.properties";

const DESCRIBING: [&str; 3] = [
    PRESENTATION_TAGS,
    SEMANTIC_CLASSIFICATIONS,
    SEMANTIC_PROPERTIES,
];

pub type NodeFacetStore = periplus::FacetStore<Uuid>;

#[derive(Default)]
struct FacetEdits {
    visited: Vec<Uuid>,
    described: Vec<Uuid>,
    restate_properties: bool,
}

impl FacetEdits {
    fn between(held: &NodeFacetStore, next: &NodeFacetStore) -> Self {
        let visits = periplus::FacetId::new(VISIT_HISTORY);
        let properties = periplus::FacetId::new(SEMANTIC_PROPERTIES);
        let describing = DESCRIBING.map(periplus::FacetId::new);
        let mut edits = Self::default();
        for id in held.unshared_nodes(next) {
            let differs = |facet| held.get(id, facet) != next.get(id, facet);
            if differs(&visits) {
                edits.visited.push(*id);
            }
            if describing.iter().any(differs) {
                edits.described.push(*id);
            }
            edits.restate_properties |= differs(&properties);
        }
        edits
    }
}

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
        self.bump_visit_revision(None);
        self.note_description_change(None);
        self.clear_handle_index();
        &mut self.facets
    }

    pub fn install_facets(&mut self, facets: NodeFacetStore) -> Result<(), ResourceSnapshotError> {
        let edits = FacetEdits::between(&self.facets, &facets);
        let previous = std::mem::replace(&mut self.facets, facets);
        if edits.restate_properties {
            self.clear_handle_index();
            if let Err(error) = self.validate_active_resource_assertion_handles() {
                self.facets = previous;
                return Err(ResourceSnapshotError::InvalidFacets(error));
            }
        }
        if !edits.visited.is_empty() {
            let pages = self.pages_named(&edits.visited);
            self.visits_changed(pages);
        }
        if !edits.described.is_empty() {
            let pages = self.pages_named(&edits.described);
            self.descriptions_changed(pages);
        }
        Ok(())
    }

    fn pages_named(&self, ids: &[Uuid]) -> Vec<NodeKey> {
        ids.iter()
            .filter_map(|id| self.get_node_key_by_id(*id))
            .collect()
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
        self.note_facet_change(key, facet);
        true
    }

    pub(super) fn note_facet_change(&mut self, page: NodeKey, facet: &str) {
        match facet {
            VISIT_HISTORY => self.bump_visit_revision(Some(page)),
            facet if DESCRIBING.contains(&facet) => self.note_description_change(Some(page)),
            _ => {},
        }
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
}
