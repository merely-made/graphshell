use kernel::graph::apply::{GraphDelta, GraphDeltaResult, apply_graph_delta};
use kernel::graph::{Graph, Retraction};
use mere::model::GraphScope;
use mere::model::SemanticStatement;

use super::*;

fn retract_via_delta(
    graph: &mut Graph,
    from: NodeKey,
    to: NodeKey,
    selector: RelationSelector,
) -> usize {
    match apply_graph_delta(graph, GraphDelta::RetractRelations { from, to, selector }) {
        GraphDeltaResult::EdgesRemoved(n) => n,
        _ => 0,
    }
}

impl Canvas {
    pub(crate) fn select_only(&mut self, key: NodeKey) {
        self.sync_attention();
        self.selected.clear();
        self.selected_links.clear();
        self.selected_link_appearances.clear();
        self.selected.insert(key);
    }

    pub fn select_by_url(&mut self, url: &str) -> bool {
        if let Some((key, _)) = self.graph.get_node_by_url(url) {
            self.select_only(key);
            true
        } else {
            false
        }
    }

    pub fn center_on_selected(&mut self) -> bool {
        let Some(&key) = self.selected.iter().next() else {
            return false;
        };
        let Some(pos) = self.view.position_of(key) else {
            return false;
        };
        self.follow = false;
        self.camera.offset.0 = self.view_w as f32 / 2.0 - pos.x * self.camera.zoom;
        self.camera.offset.1 = self.view_h as f32 / 2.0 - pos.y * self.camera.zoom;
        true
    }

    pub fn select_member(&mut self, member: uuid::Uuid) -> bool {
        match self.graph.get_node_key_by_id(member) {
            Some(key) => {
                self.select_only(key);
                true
            },
            None => false,
        }
    }

    pub fn toggle_select_member(&mut self, member: uuid::Uuid) -> bool {
        let Some(key) = self.graph.get_node_key_by_id(member) else {
            return false;
        };
        self.sync_attention();
        if !self.selected.remove(&key) {
            self.selected.insert(key);
        }
        self.selected_links.clear();
        self.selected_link_appearances.clear();
        true
    }

    pub fn remove_focused(&mut self) -> Option<uuid::Uuid> {
        if self.selected.len() != 1 {
            return None;
        }
        let key = *self.selected.iter().next()?;
        let id = self.graph.get_node(key)?.id;
        let _ = apply_graph_delta(&mut self.graph, GraphDelta::RemoveNode { key });
        self.pinned_nodes.remove(&key);
        self.sync_attention();
        self.selected.clear();
        self.selected_links.clear();
        self.selected_link_appearances.clear();
        self.reconcile_derived();
        Some(id)
    }

    pub fn clear_selection(&mut self) {
        if self.selected.is_empty() && self.selected_links.is_empty() {
            return;
        }
        self.sync_attention();
        self.selected.clear();
        self.selected_links.clear();
        self.selected_link_appearances.clear();
        self.reconcile_derived();
    }

    pub fn focused_key(&self) -> Option<NodeKey> {
        match self.selected.len() {
            1 => self.selected.iter().copied().next(),
            _ => None,
        }
    }

    pub fn tag_selected(&mut self, tag: &str) -> usize {
        let tag = tag.trim();
        if tag.is_empty() {
            return 0;
        }
        let keys: Vec<NodeKey> = self.selected.iter().copied().collect();
        let mut tagged = 0;
        for key in keys {
            if matches!(
                apply_graph_delta(
                    &mut self.graph,
                    GraphDelta::InsertNodeTag {
                        key,
                        tag: tag.to_string()
                    },
                ),
                GraphDeltaResult::NodeMetadataUpdated(true)
            ) {
                tagged += 1;
            }
        }
        tagged
    }

    pub fn tag_node(&mut self, member: uuid::Uuid, tag: &str) -> bool {
        let Some(key) = self.graph.get_node_key_by_id(member) else {
            return false;
        };
        matches!(
            apply_graph_delta(
                &mut self.graph,
                GraphDelta::InsertNodeTag {
                    key,
                    tag: tag.to_string()
                },
            ),
            GraphDeltaResult::NodeMetadataUpdated(true)
        )
    }

    pub fn tag_node_by_url(&mut self, url: &str, tag: &str) -> bool {
        let Some(member) = self.graph.get_node_by_url(url).map(|(_, node)| node.id) else {
            return false;
        };
        self.tag_node(member, tag)
    }

    pub fn untag_node(&mut self, member: uuid::Uuid, tag: &str) -> bool {
        let Some(key) = self.graph.get_node_key_by_id(member) else {
            return false;
        };
        matches!(
            apply_graph_delta(
                &mut self.graph,
                GraphDelta::RemoveNodeTag {
                    key,
                    tag: tag.to_string()
                },
            ),
            GraphDeltaResult::NodeMetadataUpdated(true)
        )
    }

    pub fn untag_node_by_url(&mut self, url: &str, tag: &str) -> bool {
        let Some(member) = self.graph.get_node_by_url(url).map(|(_, node)| node.id) else {
            return false;
        };
        self.untag_node(member, tag)
    }

    pub fn hide_selected_links(&mut self) -> usize {
        let before = self.hidden_links.len();
        self.hidden_links.extend(self.selected_links.drain());
        let hidden = self.hidden_links.len() - before;
        self.selected_link_appearances.clear();
        if hidden > 0 {
            self.resync_edge_springs();
        }
        hidden
    }

    pub fn set_hidden_link_keys(
        &mut self,
        keys: impl IntoIterator<Item = scenograph::link::LinkKey>,
    ) -> bool {
        let replacement: std::collections::HashSet<_> = keys.into_iter().collect();
        if replacement == self.hidden_links {
            return false;
        }
        self.hidden_links = replacement;
        self.resync_edge_springs();
        true
    }

    pub fn hidden_link_keys(&self) -> Vec<scenograph::link::LinkKey> {
        let mut keys: Vec<_> = self.hidden_links.iter().cloned().collect();
        keys.sort();
        keys
    }

    pub fn hidden_assertions(&self) -> &HashSet<String> {
        &self.hidden_assertions
    }

    pub fn hidden_assertion_ids(&self) -> Vec<String> {
        let mut ids: Vec<_> = self.hidden_assertions.iter().cloned().collect();
        ids.sort();
        ids
    }

    pub fn set_hidden_assertion_ids(&mut self, ids: impl IntoIterator<Item = String>) -> bool {
        let replacement: HashSet<_> = ids.into_iter().collect();
        if replacement == self.hidden_assertions {
            return false;
        }
        self.hidden_assertions = replacement;
        self.resync_edge_springs();
        true
    }

    pub fn show_all_assertions(&mut self) -> usize {
        let count = self.hidden_assertions.len();
        if count > 0 {
            self.hidden_assertions.clear();
            self.resync_edge_springs();
        }
        count
    }

    pub fn show_all_links(&mut self) -> usize {
        let link_count = self.hidden_links.len();
        let legacy_count = self.hidden_edges.len();
        let count = link_count + legacy_count;
        self.hidden_links.clear();
        self.hidden_edges.clear();
        if legacy_count > 0 || link_count > 0 {
            self.resync_edge_springs();
        }
        count
    }

    pub fn hide_selected_edges(&mut self) -> usize {
        self.hide_selected_links()
    }

    pub fn edge_between_members_hidden(&self, from_id: uuid::Uuid, to_id: uuid::Uuid) -> bool {
        self.edge_cells_between_members(from_id, to_id)
            .is_some_and(|cells| {
                !cells.is_empty() && cells.iter().all(|cell| self.hidden_edges.contains(cell))
            })
    }

    pub fn relation_between_members_hidden(
        &self,
        from_id: uuid::Uuid,
        to_id: uuid::Uuid,
        selector: RelationSelector,
    ) -> bool {
        self.edge_cell_between_members(from_id, to_id, selector)
            .is_some_and(|cell| self.hidden_edges.contains(&cell))
    }

    pub fn hide_edge_between_members(&mut self, from_id: uuid::Uuid, to_id: uuid::Uuid) -> bool {
        let Some(cells) = self.edge_cells_between_members(from_id, to_id) else {
            return false;
        };
        let changed = cells.into_iter().fold(false, |changed, cell| {
            self.hidden_edges.insert(cell) || changed
        });
        if changed {
            self.resync_edge_springs();
        }
        changed
    }

    pub fn hide_relation_between_members(
        &mut self,
        from_id: uuid::Uuid,
        to_id: uuid::Uuid,
        selector: RelationSelector,
    ) -> bool {
        let changed = self
            .edge_cell_between_members(from_id, to_id, selector)
            .is_some_and(|cell| self.hidden_edges.insert(cell));
        if changed {
            self.resync_edge_springs();
        }
        changed
    }

    pub fn show_edge_between_members(&mut self, from_id: uuid::Uuid, to_id: uuid::Uuid) -> bool {
        let Some(pair) = self.edge_pair_between_members(from_id, to_id) else {
            return false;
        };
        let before = self.hidden_edges.len();
        self.hidden_edges
            .retain(|cell| cell.endpoint_pair() != pair);
        let changed = self.hidden_edges.len() != before;
        if changed {
            self.resync_edge_springs();
        }
        changed
    }

    pub fn show_relation_between_members(
        &mut self,
        from_id: uuid::Uuid,
        to_id: uuid::Uuid,
        selector: RelationSelector,
    ) -> bool {
        let (Some(from), Some(to)) = (
            self.graph.get_node_key_by_id(from_id),
            self.graph.get_node_key_by_id(to_id),
        ) else {
            return false;
        };
        let changed = self.hidden_edges.remove(&EdgeCell { from, to, selector });
        if changed {
            self.resync_edge_springs();
        }
        changed
    }

    pub fn hidden_edge_member_pairs(&self) -> Vec<(uuid::Uuid, uuid::Uuid)> {
        self.hidden_edges
            .iter()
            .filter_map(|cell| {
                let (a, b) = cell.endpoint_pair();
                Some((self.graph.get_node(a)?.id, self.graph.get_node(b)?.id))
            })
            .collect()
    }

    pub(crate) fn edge_pair_has_visible_relation(&self, a: NodeKey, b: NodeKey) -> bool {
        self.edge_cells_between_pair(a, b)
            .into_iter()
            .any(|cell| !self.hidden_edges.contains(&cell))
    }

    fn edge_pair_between_members(
        &self,
        from_id: uuid::Uuid,
        to_id: uuid::Uuid,
    ) -> Option<(NodeKey, NodeKey)> {
        let from = self.graph.get_node_key_by_id(from_id)?;
        let to = self.graph.get_node_key_by_id(to_id)?;
        Some(if from <= to { (from, to) } else { (to, from) })
    }

    fn edge_cell_between_members(
        &self,
        from_id: uuid::Uuid,
        to_id: uuid::Uuid,
        selector: RelationSelector,
    ) -> Option<EdgeCell> {
        let from = self.graph.get_node_key_by_id(from_id)?;
        let to = self.graph.get_node_key_by_id(to_id)?;
        let found = self.graph.projected_relations().any(|(_, relation)| {
            relation.from == from
                && relation.to == to
                && crate::canvas::edge_cells::selector_for_relation_kind(&relation.kind) == selector
        });
        found.then_some(EdgeCell { from, to, selector })
    }

    fn edge_cells_between_members(
        &self,
        from_id: uuid::Uuid,
        to_id: uuid::Uuid,
    ) -> Option<Vec<EdgeCell>> {
        let from = self.graph.get_node_key_by_id(from_id)?;
        let to = self.graph.get_node_key_by_id(to_id)?;
        Some(self.edge_cells_between_pair(from, to))
    }

    fn edge_cells_between_pair(&self, a: NodeKey, b: NodeKey) -> Vec<EdgeCell> {
        let pair = if a <= b { (a, b) } else { (b, a) };
        self.graph
            .projected_relations()
            .filter_map(|(_, relation)| {
                let rel_pair = if relation.from <= relation.to {
                    (relation.from, relation.to)
                } else {
                    (relation.to, relation.from)
                };
                (rel_pair == pair).then_some(crate::canvas::edge_cells::edge_cell_for_relation(
                    relation.from,
                    relation.to,
                    &relation.kind,
                ))
            })
            .collect()
    }

    pub fn show_all_edges(&mut self) -> usize {
        self.show_all_links()
    }

    fn resync_edge_springs(&mut self) {
        self.physics_view_revision += 1;
        self.physics.sync_edge_topology(self.controller_topology());
        self.settle_physics(SETTLE_TICKS / 3);
    }

    pub fn set_node_states(&mut self, states: HashMap<uuid::Uuid, NodeState>) {
        self.node_states = states
            .into_iter()
            .filter_map(|(id, state)| self.graph.get_node_by_id(id).map(|(key, _)| (key, state)))
            .collect();
    }
}

#[path = "selection/relations.rs"]
mod relations;
