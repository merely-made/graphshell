mod views;

use crate::{
    FormeLimits, TileLayout,
    projection_geometry::{Axis, TreeGeometry},
};
use incipit::forme::FormeDocument;
use kernel::graph::Graph;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;
use workbench::{ContentSource, DropTarget, SplitAxis, Tile, TileEvent, TileId, TileTree};

pub const WORKSPACE_VERSION: u16 = 1;

pub trait WorkspacePreferences: Clone + Default + PartialEq {
    fn focused_reading(&self) -> Option<Uuid> {
        None
    }
    fn set_focused_reading(&mut self, _member: Option<Uuid>) {}
    fn visit_reading(&mut self, _member: Uuid) {}
    fn reading_after_close(&self, members: &[Uuid], stack: &[Uuid], closed: Uuid) -> Option<Uuid> {
        let _ = (members, stack, closed);
        None
    }
    fn duplicated_view(&mut self, _source: Uuid, _duplicate: Uuid) {}
    fn validate_with_limits(
        &self,
        graph_id: Uuid,
        members: &[Uuid],
        _limits: FormeLimits,
    ) -> Result<(), String> {
        self.validate(graph_id, members)
    }
    fn validate(&self, _graph_id: Uuid, _members: &[Uuid]) -> Result<(), String> {
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NoPreferences {}
impl WorkspacePreferences for NoPreferences {}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FormeWorkspace<P = NoPreferences> {
    pub version: u16,
    pub document: FormeDocument,
    #[serde(default, with = "crate::saved_geometry")]
    pub geometry: Option<TreeGeometry>,
    pub bounds: [f32; 4],
    pub locked: bool,
    pub visible: bool,
    #[serde(flatten)]
    pub preferences: P,
    tile_ids: BTreeMap<Uuid, u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    view_documents: BTreeMap<Uuid, Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    retired_through: Option<u64>,
    #[serde(skip)]
    limits: FormeLimits,
}

impl<P: WorkspacePreferences> FormeWorkspace<P> {
    pub fn new(graph_id: Uuid) -> Self {
        Self {
            version: WORKSPACE_VERSION,
            document: FormeDocument::new(graph_id, Some("Workbench".into())),
            geometry: None,
            bounds: [-240., -150., 240., 150.],
            locked: true,
            visible: true,
            tile_ids: BTreeMap::new(),
            view_documents: BTreeMap::new(),
            retired_through: None,
            limits: FormeLimits::default(),
            preferences: P::default(),
        }
    }
    pub fn layout(&self) -> TileLayout {
        TileLayout::from_arrangement_with_views(
            &self.document.arrangement,
            self.geometry.as_ref(),
            self.view_documents.clone(),
        )
    }
    pub fn keep_layout(&mut self, layout: &TileLayout) {
        let (mut arrangement, geometry) = layout.to_arrangement();
        arrangement.preserve_member_identity(&self.document.arrangement);
        self.document.arrangement = arrangement;
        self.geometry = geometry;
        self.view_documents.extend(&layout.view_documents);
    }
    fn pruned_layout(&self, graph: &Graph) -> Option<TileLayout> {
        let mut pruned = None;
        for view in self.geometry.as_ref()?.members() {
            if graph.get_node_by_id(self.document_for_view(view)).is_none() {
                pruned.get_or_insert_with(|| self.layout()).close_tile(view);
            }
        }
        pruned
    }
    pub fn reconcile(&mut self, graph: &Graph) {
        if let Some(layout) = self.pruned_layout(graph) {
            self.keep_layout(&layout);
        }
    }
    pub fn tile_tree(&self, graph: &Graph) -> Option<TileTree> {
        let layout = self.pruned_layout(graph).unwrap_or_else(|| self.layout());
        layout.to_tile_tree(|member| Tile {
            id: TileId(self.tile_ids[&member]),
            title: graph
                .get_node_by_id(self.document_for_view(member))
                .map(|(_, n)| n.title.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| self.document_for_view(member).to_string()),
            content: ContentSource::Open {
                kind: "forme.member".into(),
                id: member.to_string(),
            },
            accent: None,
        })
    }
    pub fn members(&self) -> Vec<Uuid> {
        let mut members = self
            .geometry
            .as_ref()
            .map(TreeGeometry::members)
            .unwrap_or_default();
        members.sort();
        members.dedup();
        members
    }
    pub fn project_region(
        &self,
        owner: Uuid,
        graph: &Graph,
    ) -> Result<Option<WorkspaceRegion>, String> {
        self.validate(owner)?;
        self.validate_bindings(graph)?;
        let mut region = self.region();
        region
            .cells
            .retain(|cell| graph.get_node_by_id(cell.member).is_some());
        Ok((!region.cells.is_empty()).then_some(region))
    }
    pub fn member_for_tile(&self, tile: TileId) -> Option<Uuid> {
        self.tile_ids
            .iter()
            .find(|(_, id)| **id == tile.0)
            .map(|(member, _)| *member)
            .filter(|member| self.members().contains(member))
    }
    pub fn tile_for_member(&self, member: Uuid) -> Option<TileId> {
        self.tile_ids.get(&member).copied().map(TileId)
    }
    pub fn event(&mut self, event: TileEvent, graph: &Graph) -> Result<(), String> {
        self.validate_bindings(graph)?;
        if matches!(&event, TileEvent::DividerMoved { .. })
            && self
                .members()
                .iter()
                .any(|m| graph.get_node_by_id(self.document_for_view(*m)).is_none())
        {
            return Err("Restore missing accesses before editing split dividers".into());
        }
        let admitted = |tile| {
            self.member_for_tile(tile)
                .filter(|m| graph.get_node_by_id(self.document_for_view(*m)).is_some())
                .ok_or("the access is no longer present")
        };
        let geometry_only = matches!(
            &event,
            TileEvent::Activated(_) | TileEvent::DividerMoved { .. }
        );
        let focused = match &event {
            TileEvent::Activated(tile) => Some(admitted(*tile)?),
            TileEvent::Closed(tile) => {
                let member = admitted(*tile)?;
                let stack = self
                    .layout()
                    .slot_views()
                    .find(|slot| slot.members.contains(&member))
                    .map(|slot| slot.members.to_vec())
                    .unwrap_or_default();
                self.preferences
                    .reading_after_close(&self.members(), &stack, member)
            },
            _ => self.preferences.focused_reading(),
        };
        let mut layout = self.layout();
        match event {
            TileEvent::Activated(tile) => {
                let member = admitted(tile)?;
                layout.activate(member);
            },
            TileEvent::Closed(tile) => {
                layout.close_tile(admitted(tile)?);
            },
            TileEvent::DividerMoved { split, fractions } => {
                if self.locked {
                    return Err("Unlock the forme to change its arrangement".into());
                }
                if fractions.iter().any(|f| !f.is_finite() || *f <= 0.) {
                    return Err("Split shares must be finite and positive".into());
                }
                let current = layout.split_fractions(&split.0).ok_or("unknown split")?;
                if fractions.len() != current.len() {
                    return Err("Provide one split share for each region".into());
                }
                if !layout.set_split_fractions(&split.0, &fractions) {
                    return Err("unknown split".into());
                }
            },
            TileEvent::Dragged { tile, to } => {
                if self.locked {
                    return Err("Unlock the forme to change its arrangement".into());
                }
                let member = admitted(tile)?;
                let tree = self.tile_tree(graph).ok_or("empty forme")?;
                let target = match &to {
                    DropTarget::Stack { stack, .. } => match tree_at(&tree, &stack.0) {
                        Some(TileTree::Stack(s)) => s
                            .tabs
                            .iter()
                            .find(|t| t.id != tile)
                            .map(|t| t.id)
                            .or(Some(tile)),
                        _ => None,
                    },
                    DropTarget::Edge { tile: target, .. } => Some(*target),
                    _ => return Err("This host keeps tiles in its workbench".into()),
                }
                .and_then(|t| self.member_for_tile(t))
                .filter(|member| {
                    graph
                        .get_node_by_id(self.document_for_view(*member))
                        .is_some()
                })
                .ok_or("unknown drop region")?;
                match to {
                    DropTarget::Stack { index, .. } => {
                        layout.move_to_stack_index_of(member, target, index);
                    },
                    DropTarget::Edge { edge, .. } => {
                        use workbench::Edge;
                        let (axis, after) = match edge {
                            Edge::Left => (SplitAxis::Row, false),
                            Edge::Right => (SplitAxis::Row, true),
                            Edge::Top => (SplitAxis::Column, false),
                            Edge::Bottom => (SplitAxis::Column, true),
                        };
                        if member == target {
                            layout.split_out(member, axis, after);
                        } else {
                            layout.split_beside_axis(member, target, axis, after);
                        }
                    },
                    _ => {},
                }
            },
        }
        let mut candidate = self.clone();
        candidate.preferences.set_focused_reading(focused);
        if let Some(member) = focused {
            candidate.preferences.visit_reading(member);
        }
        if geometry_only {
            candidate.geometry = layout.geometry();
        } else {
            candidate.keep_layout(&layout);
        }
        candidate.validate(self.document.graph_id)?;
        *self = candidate;
        Ok(())
    }
    pub fn view_region(&self) -> WorkspaceRegion {
        let mut cells = Vec::new();
        if let Some(geometry) = &self.geometry {
            cells_of(geometry, [0., 0., 1., 1.], &mut cells);
        }
        WorkspaceRegion {
            id: self.document.id.as_uuid(),
            bounds: self.bounds,
            cells,
            locked: self.locked,
            visible: self.visible,
        }
    }
    pub fn validate(&self, graph_id: Uuid) -> Result<(), String> {
        self.limits.check_ids(self.tile_ids.len())?;
        self.preferences.validate_with_limits(
            graph_id,
            &self.tile_ids.keys().copied().collect::<Vec<_>>(),
            self.limits,
        )?;
        if self.version != WORKSPACE_VERSION {
            return Err("unsupported forme workspace version".into());
        }
        if self.document.graph_id != graph_id {
            return Err("forme belongs to another graph session".into());
        }
        if !valid_bounds(self.bounds) {
            return Err("invalid forme extent".into());
        }
        let views = self
            .limits
            .validate(self.geometry.as_ref(), &self.view_documents)?;
        let ids: HashSet<_> = self.tile_ids.values().copied().collect();
        if ids.len() != self.tile_ids.len()
            || ids.contains(&0)
            || views
                .iter()
                .chain(self.view_documents.keys())
                .any(|m| !self.tile_ids.contains_key(m))
        {
            return Err("invalid stable tile identities".into());
        }
        let documents: HashSet<_> = views
            .into_iter()
            .map(|view| self.document_for_view(view))
            .collect();
        if documents
            != self
                .document
                .arrangement
                .referenced_members()
                .into_iter()
                .collect::<HashSet<_>>()
        {
            return Err("forme membership and geometry disagree".into());
        }
        if self.geometry.is_some() {
            let region = self.view_region();
            if region.cells.iter().any(|cell| {
                !positive_bounds(cell.bounds) || !positive_bounds(region.cell_world_bounds(cell))
            }) {
                return Err("Forme geometry collapses a tile region".into());
            }
        }
        Ok(())
    }
}
fn valid_bounds(b: [f32; 4]) -> bool {
    let (w, h) = (b[2] - b[0], b[3] - b[1]);
    b.iter().all(|v| v.is_finite()) && w.is_finite() && h.is_finite() && w >= 80. && h >= 80.
}
fn positive_bounds(b: [f32; 4]) -> bool {
    b.iter().all(|v| v.is_finite()) && b[2] > b[0] && b[3] > b[1]
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegionCell {
    pub member: Uuid,
    pub bounds: [f32; 4],
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceRegion {
    pub id: Uuid,
    pub bounds: [f32; 4],
    pub cells: Vec<RegionCell>,
    pub locked: bool,
    pub visible: bool,
}
impl WorkspaceRegion {
    pub fn cell_world_bounds(&self, cell: &RegionCell) -> [f32; 4] {
        let [x, y, r, b] = self.bounds;
        [
            x + (r - x) * cell.bounds[0],
            y + (b - y) * cell.bounds[1],
            x + (r - x) * cell.bounds[2],
            y + (b - y) * cell.bounds[3],
        ]
    }
}
fn cells_of(g: &TreeGeometry, b: [f32; 4], out: &mut Vec<RegionCell>) {
    match g {
        TreeGeometry::Stack { members, active } => {
            if let Some(member) = members.get(*active) {
                out.push(RegionCell {
                    member: *member,
                    bounds: b,
                });
            }
        },
        TreeGeometry::Split { axis, children } => {
            let total: f32 = children.iter().map(|c| c.fraction).sum();
            let i = if *axis == Axis::Row { 0 } else { 1 };
            let length = b[i + 2] - b[i];
            let mut start = b[i];
            for (index, child) in children.iter().enumerate() {
                let mut cb = b;
                cb[i] = start;
                start = if index + 1 == children.len() {
                    b[i + 2]
                } else {
                    start + length * child.fraction / total
                };
                cb[i + 2] = start;
                cells_of(&child.node, cb, out);
            }
        },
    }
}
fn tree_at<'a>(tree: &'a TileTree, path: &[usize]) -> Option<&'a TileTree> {
    if path.is_empty() {
        return Some(tree);
    }
    if let TileTree::Split { children, .. } = tree {
        tree_at(&children.get(path[0])?.tree, &path[1..])
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
