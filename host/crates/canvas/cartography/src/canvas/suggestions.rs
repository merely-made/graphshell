use std::collections::HashSet;

use kernel::graph::NodeKey;
use scenograph::suggestion::SuggestionSettings;

use super::Canvas;
use super::link_suggestions::LINK_SOURCE;

impl Canvas {
    pub fn suggestion_settings(&self) -> &SuggestionSettings {
        &self.grammar.suggestions
    }

    pub fn set_suggestion_settings(&mut self, settings: SuggestionSettings) {
        self.grammar.suggestions = settings;
        self.admit_suggestions();
    }

    pub fn offer_suggestions(
        &mut self,
        candidates: impl IntoIterator<Item = (uuid::Uuid, String)>,
    ) {
        self.grammar.offered = candidates
            .into_iter()
            .filter_map(|(member, source)| Some((self.graph.get_node_key_by_id(member)?, source)))
            .collect();
        self.admit_suggestions();
    }

    pub fn plate_fill(&self) -> f32 {
        self.fill_of(self.view.positions().map(|(key, _)| key))
    }

    fn fill_of(&self, keys: impl Iterator<Item = NodeKey>) -> f32 {
        if self.view_w == 0 || self.view_h == 0 {
            return 0.0;
        }
        let viewport = (self.view_w * self.view_h) as f32;
        let zoom = self.camera.zoom;
        let faces: f32 = keys.map(|key| (self.node_size(key) * zoom).powi(2)).sum();
        (faces / viewport).clamp(0.0, 1.0)
    }

    fn kept_content(&self) -> (usize, f32) {
        let offered: HashSet<NodeKey> = self.grammar.offered.iter().map(|(key, _)| *key).collect();
        let kept: HashSet<NodeKey> = self
            .graph
            .nodes()
            .filter(|(key, node)| !offered.contains(key) && !self.is_derived_member(node.id))
            .map(|(key, _)| key)
            .collect();
        let fill = self.fill_of(
            self.view
                .positions()
                .map(|(key, _)| key)
                .filter(|k| kept.contains(k)),
        );
        (kept.len(), fill)
    }

    pub(crate) fn admit_suggestions(&mut self) {
        self.prune_derived();
        let links = self.link_candidates();
        let mut candidates: Vec<(uuid::Uuid, String)> = self
            .grammar
            .offered
            .iter()
            .filter_map(|(key, source)| Some((self.graph.get_node(*key)?.id, source.clone())))
            .collect();
        candidates.extend(
            links
                .iter()
                .map(|link| (link.member, LINK_SOURCE.to_string())),
        );
        let (kept, fill) = self.kept_content();
        let admitted = self.grammar.suggestions.admit(candidates, kept, fill);
        self.sync_link_members(&links, &admitted);
        let keys: Vec<NodeKey> = admitted
            .iter()
            .filter_map(|member| self.graph.get_node_key_by_id(*member))
            .collect();
        self.grammar.attention_book_mut().set_suggested(keys);
    }
}
