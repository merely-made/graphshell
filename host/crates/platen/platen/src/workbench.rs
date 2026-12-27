use incipit::forme::GraphMemberId;
use workbench::SplitAxis;

use crate::ProjectionKind;

mod bridge;
mod tree;
mod views;
use tree::{Branch, Pane, Stack};

#[derive(Clone, Copy, Debug)]
pub struct SlotView<'a> {
    pub members: &'a [GraphMemberId],
    pub active: usize,
    pub weight: f32,
}

#[derive(Clone, Debug)]
pub struct TileLayout {
    mode: ProjectionKind,
    root: Option<Pane>,
    remembered_members: std::collections::BTreeSet<GraphMemberId>,
    pub(crate) view_documents: std::collections::BTreeMap<GraphMemberId, GraphMemberId>,
}

impl Default for TileLayout {
    fn default() -> Self {
        Self::new()
    }
}

impl TileLayout {
    pub fn new() -> Self {
        Self {
            mode: ProjectionKind::Cartography,
            root: None,
            view_documents: Default::default(),
            remembered_members: Default::default(),
        }
    }

    pub fn mode(&self) -> ProjectionKind {
        self.mode
    }

    pub fn is_tiled(&self) -> bool {
        matches!(self.mode, ProjectionKind::Tree)
    }

    pub fn toggle_mode(&mut self) -> ProjectionKind {
        self.mode = match self.mode {
            ProjectionKind::Cartography => ProjectionKind::Tree,
            ProjectionKind::Tree => ProjectionKind::Cartography,
        };
        self.mode
    }

    pub fn set_mode(&mut self, mode: ProjectionKind) {
        self.mode = mode;
    }

    pub fn ensure_tiled(&mut self) -> bool {
        if self.is_tiled() {
            false
        } else {
            self.mode = ProjectionKind::Tree;
            true
        }
    }

    pub fn open_members(&self) -> Vec<GraphMemberId> {
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            root.collect_members(&mut out);
        }
        out
    }

    pub fn tile_count(&self) -> usize {
        self.open_members().len()
    }

    pub fn slot_count(&self) -> usize {
        self.root.as_ref().map_or(0, Pane::leaf_count)
    }

    pub fn slot_views(&self) -> impl Iterator<Item = SlotView<'_>> {
        let mut out = Vec::new();
        if let Some(root) = &self.root {
            collect_slots(root, 1.0, &mut out);
        }
        out.into_iter()
    }

    pub fn weights(&self) -> Vec<f32> {
        self.split_fractions(&[]).unwrap_or_default()
    }

    pub fn set_weights(&mut self, weights: &[f32]) {
        self.set_split_fractions(&[], weights);
    }

    pub fn split_fractions(&self, path: &[usize]) -> Option<Vec<f32>> {
        self.root.as_ref().and_then(|r| r.fractions_at(path))
    }

    pub fn set_split_fractions(&mut self, path: &[usize], fractions: &[f32]) -> bool {
        self.root
            .as_mut()
            .is_some_and(|r| r.set_fractions_at(path, fractions))
    }

    pub fn has_tile(&self, member: GraphMemberId) -> bool {
        self.root.as_ref().is_some_and(|r| r.contains(member))
    }

    pub fn open_tile(&mut self, member: GraphMemberId) -> bool {
        if self.has_tile(member) {
            return false;
        }
        if !self.view_documents.is_empty()
            && let Some(view) = self.view_for_document(member)
        {
            self.activate(view);
            return false;
        }
        self.push_column(Pane::leaf(member));
        true
    }

    pub fn open_split(&mut self, members: &[GraphMemberId]) -> usize {
        members.iter().filter(|&&m| self.open_tile(m)).count()
    }

    pub fn open_stack(&mut self, members: &[GraphMemberId]) {
        let mut stack: Vec<GraphMemberId> = Vec::new();
        for &m in members {
            if !stack.contains(&m) {
                stack.push(m);
            }
        }
        if stack.is_empty() {
            return;
        }
        for &m in &stack {
            self.detach(m);
        }
        self.push_column(Pane::Stack(Stack {
            members: stack,
            active: 0,
        }));
    }

    pub fn open_in_slot_of(&mut self, member: GraphMemberId, target: GraphMemberId) -> bool {
        if !self.has_tile(target) {
            return false;
        }
        if member == target {
            return self.activate(member);
        }
        if self.has_tile(member) {
            self.detach(member);
        }
        self.root
            .as_mut()
            .is_some_and(|r| r.stack_into(member, target))
    }

    pub fn close_tile(&mut self, member: GraphMemberId) -> bool {
        if !self.has_tile(member) {
            return false;
        }
        self.detach(member);
        if !self.view_documents.contains_key(&member) {
            self.remembered_members.insert(member);
        }
        true
    }

    pub fn activate(&mut self, member: GraphMemberId) -> bool {
        self.root.as_mut().is_some_and(|r| r.activate(member))
    }

    pub fn move_to_slot_of(&mut self, dragged: GraphMemberId, target: GraphMemberId) -> bool {
        if dragged == target || !self.has_tile(dragged) || !self.has_tile(target) {
            return false;
        }
        self.detach(dragged);
        self.root
            .as_mut()
            .is_some_and(|r| r.stack_into(dragged, target))
    }

    pub fn move_to_stack_index_of(
        &mut self,
        dragged: GraphMemberId,
        target: GraphMemberId,
        index: usize,
    ) -> bool {
        if dragged == target || !self.has_tile(dragged) || !self.has_tile(target) {
            return false;
        }
        self.detach(dragged);
        self.root
            .as_mut()
            .is_some_and(|r| r.stack_into_at(dragged, target, index))
    }

    pub fn split_beside(
        &mut self,
        dragged: GraphMemberId,
        target: GraphMemberId,
        after: bool,
    ) -> bool {
        self.split_beside_axis(dragged, target, SplitAxis::Row, after)
    }

    pub fn split_beside_axis(
        &mut self,
        dragged: GraphMemberId,
        target: GraphMemberId,
        axis: SplitAxis,
        after: bool,
    ) -> bool {
        if dragged == target || !self.has_tile(dragged) || !self.has_tile(target) {
            return false;
        }
        self.detach(dragged);
        self.root
            .as_mut()
            .is_some_and(|r| r.split_beside(dragged, target, axis, after))
    }

    pub fn split_out(&mut self, dragged: GraphMemberId, axis: SplitAxis, after: bool) -> bool {
        let Some(anchor) = self.cell_sibling(dragged) else {
            return false;
        };
        self.split_beside_axis(dragged, anchor, axis, after)
    }

    fn cell_sibling(&self, member: GraphMemberId) -> Option<GraphMemberId> {
        self.root.as_ref().and_then(|r| r.sibling_in_stack(member))
    }

    pub fn stack_all(&mut self) {
        let members = self.open_members();
        if members.len() > 1 {
            self.root = Some(Pane::Stack(Stack { members, active: 0 }));
        }
    }

    pub fn split_all(&mut self) {
        let members = self.open_members();
        self.root = match members.len() {
            0 => None,
            1 => Some(Pane::leaf(members[0])),
            n => {
                let frac = 1.0 / n as f32;
                Some(Pane::Split {
                    axis: SplitAxis::Row,
                    children: members
                        .into_iter()
                        .map(|m| Branch {
                            fraction: frac,
                            pane: Pane::leaf(m),
                        })
                        .collect(),
                })
            },
        };
    }

    pub fn clear_tiles(&mut self) {
        self.remembered_members.extend(
            self.open_members()
                .into_iter()
                .filter(|member| !self.view_documents.contains_key(member)),
        );
        self.root = None;
    }

    pub fn to_tile_tree(
        &self,
        mut tile_for: impl FnMut(GraphMemberId) -> workbench::Tile,
    ) -> Option<workbench::TileTree> {
        self.root.as_ref().map(|r| r.to_tile_tree(&mut tile_for))
    }

    fn push_column(&mut self, pane: Pane) {
        match self.root.take() {
            None => self.root = Some(pane),
            Some(Pane::Split {
                axis: SplitAxis::Row,
                mut children,
            }) => {
                let frac = 1.0 / (children.len() + 1) as f32;
                for b in &mut children {
                    b.fraction *= 1.0 - frac;
                }
                children.push(Branch {
                    fraction: frac,
                    pane,
                });
                self.root = Some(Pane::Split {
                    axis: SplitAxis::Row,
                    children,
                });
            },
            Some(other) => {
                self.root = Some(Pane::Split {
                    axis: SplitAxis::Row,
                    children: vec![
                        Branch {
                            fraction: 0.5,
                            pane: other,
                        },
                        Branch {
                            fraction: 0.5,
                            pane,
                        },
                    ],
                });
            },
        }
    }

    fn detach(&mut self, member: GraphMemberId) {
        if let Some(root) = &mut self.root {
            root.remove(member);
            if root.is_empty() {
                self.root = None;
            }
        }
    }
}

pub type Workbench = TileLayout;

fn collect_slots<'a>(pane: &'a Pane, weight: f32, out: &mut Vec<SlotView<'a>>) {
    match pane {
        Pane::Stack(s) => out.push(SlotView {
            members: &s.members,
            active: s.active,
            weight,
        }),
        Pane::Split { children, .. } => {
            for b in children {
                collect_slots(&b.pane, b.fraction, out);
            }
        },
    }
}

#[cfg(test)]
mod tests;
