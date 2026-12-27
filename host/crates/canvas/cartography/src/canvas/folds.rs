use incipit::curation::{FoldId, FoldRecord, FoldRule, FoldStandIn};
use kernel::geometry::PortablePoint;
use kernel::graph::NodeKey;
use mere::profile::intern::TermId;

use super::fold_projection::{
    FOLD_SUMMARY_RADIUS, FoldProjection, FoldTraversalDirection, edge_family_name, fold_keys,
    hierarchy_closure, project_fold,
};
use super::{Canvas, FoldViewState};

pub(crate) const FOLD_BADGE_REACH: f32 = 12.0;

#[derive(Clone, Debug, PartialEq)]
pub struct FoldBadge {
    pub fold: FoldId,
    pub stand_in: Option<uuid::Uuid>,
    pub at: (f32, f32),
    pub text: String,
    pub label: Option<String>,
}

fn mint_fold_id() -> FoldId {
    FoldId::new(uuid::Uuid::new_v4().to_string())
}

impl Canvas {
    fn fold_view_state(&self) -> FoldViewState {
        FoldViewState {
            folds: self.folds.clone(),
            selected: self.selected.clone(),
            selected_links: self.selected_links.clone(),
            selected_link_appearances: self.selected_link_appearances.clone(),
        }
    }

    fn push_fold_undo(&mut self) {
        self.fold_undo.push(self.fold_view_state());
        self.fold_redo.clear();
    }

    fn apply_fold_view_state(&mut self, state: FoldViewState) {
        self.folds = state.folds;
        self.sync_fold_motion();
        self.rebind_map_focus();
        self.fold_press = None;
        self.sync_attention();
        self.selected = state.selected;
        self.selected_links = state.selected_links;
        self.selected_link_appearances = state.selected_link_appearances;
    }

    fn fold_view_state_is_current(&self, state: &FoldViewState) -> bool {
        state
            .folds
            .iter()
            .all(|record| fold_keys(&self.graph, record).is_some())
            && state
                .selected
                .iter()
                .all(|&key| self.graph.get_node(key).is_some())
    }

    fn member_id(&self, key: NodeKey) -> Option<String> {
        self.graph.get_node(key).map(|node| node.id.to_string())
    }

    fn fold_index(&self, id: &FoldId) -> Option<usize> {
        self.folds.iter().position(|record| &record.id == id)
    }

    fn add_fold(&mut self, record: FoldRecord, absorb: bool) -> Option<FoldId> {
        project_fold(&self.graph, &record)?;
        let mut absorbed = Vec::new();
        for (index, active) in self.folds.iter().enumerate() {
            if !active.overlaps(&record) {
                continue;
            }
            if absorb && active.members.iter().all(|member| record.contains(member)) {
                absorbed.push(index);
            } else {
                return None;
            }
        }
        let id = record.id.clone();
        self.push_fold_undo();
        for index in absorbed.into_iter().rev() {
            self.folds.remove(index);
        }
        self.folds.push(record);
        self.sync_fold_motion();
        self.rebind_map_focus();
        self.fold_press = None;
        self.sync_attention();
        self.selected.clear();
        self.selected_links.clear();
        self.selected_link_appearances.clear();
        Some(id)
    }

    pub fn fold_selected(&mut self, source_scope: impl Into<String>) -> Option<FoldId> {
        let members: Vec<String> = self
            .selected
            .iter()
            .filter_map(|&key| self.member_id(key))
            .collect();
        let record = FoldRecord::selection(mint_fold_id(), source_scope, members).ok()?;
        self.add_fold(record, false)
    }

    pub fn collapse_descendants(
        &mut self,
        root: NodeKey,
        hierarchy_family: TermId,
        direction: FoldTraversalDirection,
        source_scope: impl Into<String>,
    ) -> Option<FoldId> {
        let root_id = self.member_id(root)?;
        let members: Vec<String> =
            hierarchy_closure(&self.graph, root, hierarchy_family, direction)
                .into_iter()
                .filter_map(|key| self.member_id(key))
                .collect();
        let record = FoldRecord::new(
            mint_fold_id(),
            source_scope,
            members,
            FoldStandIn::Member(root_id.clone()),
            Some(FoldRule::Descendants {
                root: root_id,
                family: edge_family_name(hierarchy_family).to_string(),
                direction: direction.into(),
            }),
            None,
        )
        .ok()?;
        self.add_fold(record, true)
    }

    pub fn expand_fold(&mut self, id: &FoldId) -> bool {
        let Some(index) = self.fold_index(id) else {
            return false;
        };
        let Some(projection) = project_fold(&self.graph, &self.folds[index]) else {
            return false;
        };
        if !self.clear_fold_corridor(&projection) {
            return false;
        }
        self.push_fold_undo();
        self.folds.remove(index);
        self.sync_fold_motion();
        self.fold_press = None;
        self.sync_attention();
        self.selected = projection.members.into_iter().collect();
        self.selected_links.clear();
        self.selected_link_appearances.clear();
        true
    }

    pub fn fold_of_member(&self, member: uuid::Uuid) -> Option<FoldId> {
        let member = member.to_string();
        self.folds
            .iter()
            .find(|record| record.contains(&member))
            .map(|record| record.id.clone())
    }

    pub fn expand_selected_fold(&mut self) -> bool {
        let selected = self
            .folds
            .iter()
            .find(|record| {
                record.stand_in_member().is_some_and(|member| {
                    self.selected
                        .iter()
                        .any(|&key| self.member_id(key).as_deref() == Some(member))
                })
            })
            .or(self.folds.last())
            .map(|record| record.id.clone());
        selected.is_some_and(|id| self.expand_fold(&id))
    }

    pub fn set_fold_label(&mut self, id: &FoldId, label: Option<String>) -> bool {
        let Some(index) = self.fold_index(id) else {
            return false;
        };
        let mut record = self.folds[index].clone();
        record.label = label;
        if record.validate().is_err() || record == self.folds[index] {
            return false;
        }
        self.push_fold_undo();
        self.folds[index] = record;
        true
    }

    pub fn undo_fold(&mut self) -> bool {
        let Some(previous) = self.fold_undo.pop() else {
            return false;
        };
        if !self.fold_view_state_is_current(&previous) {
            return false;
        }
        self.fold_redo.push(self.fold_view_state());
        self.apply_fold_view_state(previous);
        true
    }

    pub fn redo_fold(&mut self) -> bool {
        let Some(next) = self.fold_redo.pop() else {
            return false;
        };
        if !self.fold_view_state_is_current(&next) {
            return false;
        }
        self.fold_undo.push(self.fold_view_state());
        self.apply_fold_view_state(next);
        true
    }

    pub fn fold_projections(&self) -> Vec<FoldProjection> {
        self.folds
            .iter()
            .filter(|record| self.fold_visible(record))
            .filter_map(|record| project_fold(&self.graph, record))
            .collect()
    }

    pub fn fold_summary_centers(&self) -> Vec<PortablePoint> {
        self.fold_projections()
            .iter()
            .filter(|projection| projection.stand_in.is_none())
            .filter_map(|projection| projection.summary_center(|key| self.world_position(key)))
            .collect()
    }

    pub fn fold_hidden_keys(&self) -> std::collections::HashSet<NodeKey> {
        self.fold_projections()
            .iter()
            .flat_map(FoldProjection::hidden)
            .collect()
    }

    pub fn fold_records(&self) -> &[FoldRecord] {
        &self.folds
    }

    pub fn restore_folds(
        &mut self,
        records: impl IntoIterator<Item = FoldRecord>,
    ) -> Vec<FoldRecord> {
        let mut kept: Vec<FoldRecord> = Vec::new();
        let mut refused = Vec::new();
        for record in records {
            let current = fold_keys(&self.graph, &record).is_some();
            if current
                && kept
                    .iter()
                    .all(|active| active.id != record.id && !active.overlaps(&record))
            {
                kept.push(record);
            } else {
                refused.push(record);
            }
        }
        if !kept.is_empty() {
            self.sync_attention();
            self.selected.clear();
            self.selected_links.clear();
            self.selected_link_appearances.clear();
        }
        self.folds = kept;
        self.sync_fold_motion();
        self.fold_press = None;
        refused
    }

    fn fold_visible(&self, record: &FoldRecord) -> bool {
        fold_keys(&self.graph, record).is_some_and(|(members, _)| {
            members.iter().all(|&key| self.scope_holds(key))
        })
    }

    pub(crate) fn fold_hides(&self, key: NodeKey) -> bool {
        if self.folds.is_empty() {
            return false;
        }
        let Some(node) = self.graph.get_node(key) else {
            return false;
        };
        let mut buffer = uuid::Uuid::encode_buffer();
        let id: &str = node.id.hyphenated().encode_lower(&mut buffer);
        self.folds.iter().any(|record| {
            record.contains(id) && record.stand_in_member() != Some(id) && self.fold_visible(record)
        })
    }

    pub(crate) fn node_visible_in_canvas(&self, key: NodeKey) -> bool {
        self.node_in_scope(key)
    }

    pub(crate) fn fold_badge_anchor(
        &self,
        projection: &FoldProjection,
        position_of: impl FnMut(NodeKey) -> Option<PortablePoint>,
    ) -> Option<(f32, f32)> {
        let z = self.camera.zoom;
        match projection.stand_in {
            Some(key) => {
                let mut position_of = position_of;
                let (x, y) = self.camera.to_screen(position_of(key)?);
                let half = self.node_size(key) * 0.5 * z;
                Some((x + half, y - self.node_height(key) * z - half))
            },
            None => {
                let (x, y) = self
                    .camera
                    .to_screen(projection.summary_center(position_of)?);
                let reach = FOLD_SUMMARY_RADIUS * z;
                Some((x + reach, y - reach))
            },
        }
    }

    fn world_position(&self, key: NodeKey) -> Option<PortablePoint> {
        self.world_position_of(key)
    }

    pub fn fold_badges(&self) -> Vec<FoldBadge> {
        self.fold_projections()
            .into_iter()
            .filter_map(|projection| {
                let at = self.fold_badge_anchor(&projection, |key| self.world_position(key))?;
                Some(FoldBadge {
                    stand_in: projection
                        .stand_in
                        .and_then(|key| self.graph.get_node(key).map(|node| node.id)),
                    at,
                    text: projection.badge(),
                    label: projection.label,
                    fold: projection.fold_id,
                })
            })
            .collect()
    }

    pub(crate) fn fold_stand_in_at_screen(&self, cursor: (f32, f32)) -> Option<FoldId> {
        let reaches =
            |(x, y): (f32, f32), radius: f32| (cursor.0 - x).hypot(cursor.1 - y) <= radius;
        self.fold_projections().into_iter().find_map(|projection| {
            let position_of = |key| self.world_position(key);
            let badge = self.fold_badge_anchor(&projection, position_of)?;
            let on_body = projection.stand_in.is_none()
                && projection
                    .summary_center(position_of)
                    .map(|center| self.camera.to_screen(center))
                    .is_some_and(|center| reaches(center, FOLD_SUMMARY_RADIUS * self.camera.zoom));
            (on_body || reaches(badge, FOLD_BADGE_REACH)).then_some(projection.fold_id)
        })
    }
}
