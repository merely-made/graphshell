use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use super::Graph;
use super::identity::NodeKey;
use super::node_facets::{
    ARRANGEMENT_FRAME_LAYOUT, ARRANGEMENT_PIN, ARRANGEMENT_SPLIT_OFFER_SUPPRESSED,
    PRESENTATION_TAGS, PROVENANCE_DERIVATIONS, PROVENANCE_IMPORT, SEMANTIC_CLASSIFICATIONS,
    SEMANTIC_PROPERTIES, VISIT_HISTORY, VisitHistoryFacet,
};
use super::resource_content::LiteralWrite;
use crate::types::{
    ClassificationScheme, ClassificationStatus, FrameLayoutHint, ImageRef, ImageRole,
    NodeClassification, NodeImportProvenance, NodeProperty, NodeTagPresentationState,
};

impl Graph {
    pub(crate) fn set_node_title(&mut self, key: NodeKey, title: String) -> bool {
        let Some(node) = self.inner.node_mut(key) else {
            return false;
        };
        if node.title == title {
            return false;
        }
        node.title = title;
        self.bump_content_revision(key);
        true
    }

    pub(crate) fn set_node_image(
        &mut self,
        key: NodeKey,
        role: ImageRole,
        image: ImageRef,
    ) -> bool {
        let Some(node) = self.inner.node_mut(key) else {
            return false;
        };
        if node.images.get(&role) == Some(&image) {
            return false;
        }
        node.images.insert(role, image);
        true
    }

    pub fn set_node_nested(&mut self, key: NodeKey, nested: Option<muniment::LogId>) -> bool {
        let Some(node) = self.inner.node_mut(key) else {
            return false;
        };
        if node.nested == nested {
            return false;
        }
        node.nested = nested;
        true
    }

    pub(crate) fn set_node_mime_hint(&mut self, key: NodeKey, mime_hint: Option<String>) -> bool {
        let Some(node) = self.inner.node_mut(key) else {
            return false;
        };
        if node.media_type == mime_hint {
            return false;
        }
        node.media_type = mime_hint;
        self.note_description_change(Some(key));
        true
    }

    pub(crate) fn set_node_content(
        &mut self,
        key: NodeKey,
        content: Option<super::ContentHash>,
    ) -> bool {
        let Some(node) = self.inner.node_mut(key) else {
            return false;
        };
        if node.content == content {
            return false;
        }
        node.content = content;
        if node.content.is_some() {
            node.body = None;
        }
        true
    }

    pub(crate) fn set_node_pinned(&mut self, key: NodeKey, is_pinned: bool) -> bool {
        if self.inner.node(key).is_none() {
            return false;
        }
        if self.node_is_pinned(key) == Some(is_pinned) {
            return false;
        }
        self.set_node_facet(key, ARRANGEMENT_PIN, &is_pinned)
    }

    pub(crate) fn append_frame_layout_hint(&mut self, key: NodeKey, hint: FrameLayoutHint) -> bool {
        if self.inner.node(key).is_none() {
            return false;
        }
        let mut hints =
            self.node_facet_or_default::<Vec<FrameLayoutHint>>(key, ARRANGEMENT_FRAME_LAYOUT);
        hints.push(hint);
        self.set_node_facet(key, ARRANGEMENT_FRAME_LAYOUT, &hints)
    }

    pub(crate) fn remove_frame_layout_hint_at(&mut self, key: NodeKey, hint_index: usize) -> bool {
        if self.inner.node(key).is_none() {
            return false;
        }
        let mut hints =
            self.node_facet_or_default::<Vec<FrameLayoutHint>>(key, ARRANGEMENT_FRAME_LAYOUT);
        if hint_index >= hints.len() {
            return false;
        }
        hints.remove(hint_index);
        self.set_node_facet(key, ARRANGEMENT_FRAME_LAYOUT, &hints)
    }

    pub(crate) fn move_frame_layout_hint(
        &mut self,
        key: NodeKey,
        from_index: usize,
        to_index: usize,
    ) -> bool {
        if self.inner.node(key).is_none() {
            return false;
        }
        let mut hints =
            self.node_facet_or_default::<Vec<FrameLayoutHint>>(key, ARRANGEMENT_FRAME_LAYOUT);
        if from_index >= hints.len() || to_index >= hints.len() || from_index == to_index {
            return false;
        }
        let hint = hints.remove(from_index);
        hints.insert(to_index, hint);
        self.set_node_facet(key, ARRANGEMENT_FRAME_LAYOUT, &hints)
    }

    pub(crate) fn set_frame_split_offer_suppressed(
        &mut self,
        key: NodeKey,
        suppressed: bool,
    ) -> bool {
        if self.inner.node(key).is_none() {
            return false;
        }
        if self.frame_split_offer_suppressed(key) == Some(suppressed) {
            return false;
        }
        self.set_node_facet(key, ARRANGEMENT_SPLIT_OFFER_SUPPRESSED, &suppressed)
    }

    pub fn frame_layout_hints(&self, key: NodeKey) -> Option<Vec<FrameLayoutHint>> {
        self.get_node(key)?;
        Some(self.node_facet_or_default(key, ARRANGEMENT_FRAME_LAYOUT))
    }

    pub fn frame_split_offer_suppressed(&self, key: NodeKey) -> Option<bool> {
        self.get_node(key)?;
        Some(self.node_facet_or_default(key, ARRANGEMENT_SPLIT_OFFER_SUPPRESSED))
    }

    pub fn node_is_pinned(&self, key: NodeKey) -> Option<bool> {
        self.get_node(key)?;
        Some(self.node_facet_or_default(key, ARRANGEMENT_PIN))
    }

    pub(crate) fn legacy_insert_node_tag(&mut self, key: NodeKey, tag: String) -> bool {
        let inserted = {
            let Some(node) = self.inner.node_mut(key) else {
                return false;
            };
            node.tags.insert(tag.clone())
        };
        if inserted {
            self.note_description_change(Some(key));
            let mut presentation =
                self.node_facet_or_default::<NodeTagPresentationState>(key, PRESENTATION_TAGS);
            if !presentation.ordered_tags.contains(&tag) {
                presentation.ordered_tags.push(tag);
                self.set_node_facet(key, PRESENTATION_TAGS, &presentation);
            }
        }
        inserted
    }

    pub(crate) fn legacy_remove_node_tag(&mut self, key: NodeKey, tag: &str) -> bool {
        let removed = {
            let Some(node) = self.inner.node_mut(key) else {
                return false;
            };
            node.tags.remove(tag)
        };
        if removed {
            self.note_description_change(Some(key));
            let mut presentation =
                self.node_facet_or_default::<NodeTagPresentationState>(key, PRESENTATION_TAGS);
            presentation.ordered_tags.retain(|entry| entry != tag);
            presentation.icon_overrides.remove(tag);
            self.set_node_facet(key, PRESENTATION_TAGS, &presentation);
        }
        removed
    }

    pub(crate) fn set_node_body(&mut self, key: NodeKey, body: Option<String>) -> bool {
        let Some(node) = self.inner.node_mut(key) else {
            return false;
        };
        let clears_content = body.is_some() && node.content.is_some();
        if node.body == body && !clears_content {
            return false;
        }
        node.body = body;
        if node.body.is_some() {
            node.content = None;
        }
        true
    }

    pub(crate) fn legacy_append_node_property(
        &mut self,
        key: NodeKey,
        property: NodeProperty,
    ) -> Result<bool, super::resource_content::ContentError> {
        let Some(node_id) = self.inner.node(key).map(|node| node.id) else {
            return Ok(false);
        };
        let mut properties =
            self.node_facet_or_default::<Vec<NodeProperty>>(key, SEMANTIC_PROPERTIES);
        if let Some(existing) = properties
            .iter_mut()
            .find(|existing| existing.content_eq(&property))
        {
            if existing.asserted_at_ms != property.asserted_at_ms {
                existing.asserted_at_ms = property.asserted_at_ms;
                return Ok(self.set_node_facet(key, SEMANTIC_PROPERTIES, &properties));
            }
            return Ok(false);
        }
        properties.push(property);
        self.admit_literals(LiteralWrite::Surface(node_id, &properties))?;
        Ok(self.set_node_facet(key, SEMANTIC_PROPERTIES, &properties))
    }

    pub fn node_tags(&self, key: NodeKey) -> Option<&HashSet<String>> {
        self.get_node(key).map(|node| &node.tags)
    }

    pub fn node_tag_presentation(&self, key: NodeKey) -> Option<NodeTagPresentationState> {
        self.get_node(key)?;
        Some(self.node_facet_or_default(key, PRESENTATION_TAGS))
    }

    pub fn node_import_provenance(&self, key: NodeKey) -> Option<Vec<NodeImportProvenance>> {
        self.get_node(key)?;
        Some(self.node_facet_or_default(key, PROVENANCE_IMPORT))
    }

    pub fn node_classifications(&self, key: NodeKey) -> Option<Vec<NodeClassification>> {
        self.get_node(key)?;
        Some(match self.shown_resource_id(key) {
            Some(id) => self
                .resource_classification_variants(id)
                .into_iter()
                .map(|entry| entry.classification)
                .collect(),
            None => self.legacy_node_classifications(key).unwrap_or_default(),
        })
    }

    pub fn legacy_node_classifications(&self, key: NodeKey) -> Option<Vec<NodeClassification>> {
        self.get_node(key)?;
        Some(self.node_facet_or_default(key, SEMANTIC_CLASSIFICATIONS))
    }

    pub fn node_properties(&self, key: NodeKey) -> Option<Vec<NodeProperty>> {
        self.get_node(key)?;
        Some(match self.shown_resource_id(key) {
            Some(id) => self.resource_properties(id),
            None => self.legacy_node_properties(key).unwrap_or_default(),
        })
    }

    pub fn legacy_node_properties(&self, key: NodeKey) -> Option<Vec<NodeProperty>> {
        self.get_node(key)?;
        Some(self.node_facet_or_default(key, SEMANTIC_PROPERTIES))
    }

    pub fn node_derivations(&self, key: NodeKey) -> Option<Vec<crate::types::NodeDerivation>> {
        self.get_node(key)?;
        Some(self.node_facet_or_default(key, PROVENANCE_DERIVATIONS))
    }

    pub(crate) fn legacy_add_node_classification(
        &mut self,
        key: NodeKey,
        classification: NodeClassification,
    ) -> bool {
        if self.inner.node(key).is_none() {
            return false;
        }
        let mut classifications =
            self.node_facet_or_default::<Vec<NodeClassification>>(key, SEMANTIC_CLASSIFICATIONS);
        let already_exists = classifications
            .iter()
            .any(|c| c.scheme == classification.scheme && c.value == classification.value);
        if already_exists {
            return false;
        }
        classifications.push(classification);
        self.set_node_facet(key, SEMANTIC_CLASSIFICATIONS, &classifications)
    }

    pub(crate) fn record_derivation(
        &mut self,
        key: NodeKey,
        derivation: crate::types::NodeDerivation,
    ) -> bool {
        if self.inner.node(key).is_none() {
            return false;
        }
        let mut derivations = self.node_facet_or_default::<Vec<crate::types::NodeDerivation>>(
            key,
            PROVENANCE_DERIVATIONS,
        );
        if derivations.contains(&derivation) {
            return false;
        }
        derivations.push(derivation);
        self.set_node_facet(key, PROVENANCE_DERIVATIONS, &derivations)
    }

    pub(crate) fn legacy_remove_node_classification(
        &mut self,
        key: NodeKey,
        scheme: &ClassificationScheme,
        value: &str,
    ) -> bool {
        if self.inner.node(key).is_none() {
            return false;
        }
        let mut classifications =
            self.node_facet_or_default::<Vec<NodeClassification>>(key, SEMANTIC_CLASSIFICATIONS);
        let before = classifications.len();
        classifications.retain(|c| !(c.scheme == *scheme && c.value == value));
        if classifications.len() == before {
            return false;
        }
        self.set_node_facet(key, SEMANTIC_CLASSIFICATIONS, &classifications)
    }

    pub(crate) fn legacy_set_node_classification_status(
        &mut self,
        key: NodeKey,
        scheme: &ClassificationScheme,
        value: &str,
        status: ClassificationStatus,
    ) -> bool {
        if self.inner.node(key).is_none() {
            return false;
        }
        let mut classifications =
            self.node_facet_or_default::<Vec<NodeClassification>>(key, SEMANTIC_CLASSIFICATIONS);
        let mut found = false;
        for c in &mut classifications {
            if c.scheme == *scheme && c.value == value {
                c.status = status.clone();
                found = true;
            }
        }
        found && self.set_node_facet(key, SEMANTIC_CLASSIFICATIONS, &classifications)
    }

    pub(crate) fn legacy_set_node_primary_classification(
        &mut self,
        key: NodeKey,
        scheme: &ClassificationScheme,
        value: &str,
    ) -> bool {
        if self.inner.node(key).is_none() {
            return false;
        }
        let mut classifications =
            self.node_facet_or_default::<Vec<NodeClassification>>(key, SEMANTIC_CLASSIFICATIONS);
        let mut found = false;
        for c in &mut classifications {
            if c.scheme == *scheme {
                c.primary = c.value == value;
                if c.value == value {
                    found = true;
                }
            }
        }
        found && self.set_node_facet(key, SEMANTIC_CLASSIFICATIONS, &classifications)
    }

    pub(crate) fn set_node_tag_icon_override(
        &mut self,
        key: NodeKey,
        tag: &str,
        icon: Option<crate::types::BadgeIcon>,
    ) -> bool {
        let Some(tags) = self.node_content_tags(key) else {
            return false;
        };
        if !tags.contains(tag) || tag.starts_with('#') || tag.starts_with("udc:") {
            return false;
        }
        let mut presentation =
            self.node_facet_or_default::<NodeTagPresentationState>(key, PRESENTATION_TAGS);
        match icon {
            Some(icon) => {
                if presentation.icon_overrides.get(tag) == Some(&icon) {
                    return false;
                }
                presentation.icon_overrides.insert(tag.to_string(), icon);
                self.set_node_facet(key, PRESENTATION_TAGS, &presentation)
            },
            None => {
                if presentation.icon_overrides.remove(tag).is_none() {
                    return false;
                }
                self.set_node_facet(key, PRESENTATION_TAGS, &presentation)
            },
        }
    }

    pub(crate) fn touch_node_last_visited_now(&mut self, key: NodeKey) -> bool {
        self.set_node_last_visited_at_ms(key, Graph::epoch_ms())
    }

    pub(crate) fn set_node_last_visited_at_ms(&mut self, key: NodeKey, timestamp_ms: u64) -> bool {
        if self.inner.node(key).is_none() {
            return false;
        }
        let mut history = self.node_facet_or_default::<VisitHistoryFacet>(key, VISIT_HISTORY);
        history.last_visited_ms = Some(timestamp_ms);
        self.set_node_facet(key, VISIT_HISTORY, &history)
    }

    pub(crate) fn set_node_last_session_visited(
        &mut self,
        key: NodeKey,
        last_session_visited: u64,
    ) -> bool {
        if self.inner.node(key).is_none() {
            return false;
        }
        let mut history = self.node_facet_or_default::<VisitHistoryFacet>(key, VISIT_HISTORY);
        if history.last_session_visited == last_session_visited {
            return false;
        }
        history.last_session_visited = last_session_visited;
        self.set_node_facet(key, VISIT_HISTORY, &history)
    }

    pub fn node_last_visited(&self, key: NodeKey) -> Option<SystemTime> {
        self.get_node(key)?;
        self.node_facet_or_default::<VisitHistoryFacet>(key, VISIT_HISTORY)
            .last_visited_ms
            .map(|milliseconds| UNIX_EPOCH + std::time::Duration::from_millis(milliseconds))
    }

    pub fn node_last_session_visited(&self, key: NodeKey) -> Option<u64> {
        self.get_node(key)?;
        Some(
            self.node_facet_or_default::<VisitHistoryFacet>(key, VISIT_HISTORY)
                .last_session_visited,
        )
    }

    pub(crate) fn set_node_trails(
        &mut self,
        mut trails: Vec<super::NodeTrail>,
    ) -> Vec<super::NodeTrail> {
        trails.retain(|trail| {
            uuid::Uuid::parse_str(&trail.node_id)
                .is_ok_and(|id| self.get_node_key_by_id(id).is_some())
        });
        match self.nav.set_trails(&trails) {
            Ok(true) => trails,
            Ok(false) | Err(_) => Vec::new(),
        }
    }

    pub(crate) fn set_node_history_state(
        &mut self,
        key: NodeKey,
        history_entries: Vec<String>,
        history_index: usize,
    ) -> bool {
        let Some(id) = self.inner.node(key).map(|n| n.id) else {
            return false;
        };
        let clamped_index = if history_entries.is_empty() {
            0
        } else {
            history_index.min(history_entries.len() - 1)
        };
        let current = self.nav.projection(id);
        if current.entries == history_entries && current.current_index == clamped_index {
            return false;
        }
        self.nav.remove(id);
        self.nav.seed_linear(id, history_entries, clamped_index);
        true
    }
}
