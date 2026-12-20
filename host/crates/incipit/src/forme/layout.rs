use crate::forme::MemberId;
use crate::forme::Rect;
use crate::forme::subgraph::SubgraphId;
use crate::forme::member::{Lifecycle, SplitDirection};
use crate::forme::topology::TreeRow;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayoutMode {
    TreeStyleTabs,
    FlatTabs,
    SplitPanes,
}

impl Default for LayoutMode {
    fn default() -> Self {
        Self::TreeStyleTabs
    }
}

#[derive(Clone, Debug)]
pub struct LayoutResult<N: MemberId> {
    pub pane_rects: HashMap<N, Rect>,
    pub split_boundaries: Vec<SplitBoundary<N>>,
    pub tab_order: Vec<TabEntry<N>>,
    pub tree_rows: Vec<OwnedTreeRow<N>>,
    pub active: Option<N>,
}

#[derive(Clone, Debug)]
pub struct SplitBoundary<N: MemberId> {
    pub before: N,
    pub after: N,
    pub direction: SplitDirection,
    pub axis_position: f32,
    pub cross_start: f32,
    pub cross_end: f32,
    pub container_extent: f32,
}

#[derive(Clone, Debug)]
pub struct TabEntry<N: MemberId> {
    pub member: N,
    pub lifecycle: Lifecycle,
    pub is_anchor: bool,
    pub depth: usize,
    pub subgraph_id: Option<SubgraphId>,
}

#[derive(Clone, Debug)]
pub struct OwnedTreeRow<N: MemberId> {
    pub member: N,
    pub depth: usize,
    pub is_expanded: bool,
    pub has_children: bool,
    pub is_last_sibling: bool,
    pub subgraph_id: Option<SubgraphId>,
}

impl<'a, N: MemberId> From<TreeRow<'a, N>> for OwnedTreeRow<N> {
    fn from(row: TreeRow<'a, N>) -> Self {
        Self {
            member: row.member.clone(),
            depth: row.depth,
            is_expanded: row.is_expanded,
            has_children: row.has_children,
            is_last_sibling: row.is_last_sibling,
            subgraph_id: row.subgraph_id,
        }
    }
}

pub trait GraphTreeRenderer<N: MemberId> {
    type Ctx;
    type Out;

    fn render_tree_tabs(
        &mut self,
        tree: &crate::forme::tree::GraphTree<N>,
        rows: &[OwnedTreeRow<N>],
        ctx: &mut Self::Ctx,
    ) -> Self::Out;

    fn render_flat_tabs(
        &mut self,
        tree: &crate::forme::tree::GraphTree<N>,
        tabs: &[TabEntry<N>],
        ctx: &mut Self::Ctx,
    ) -> Self::Out;

    fn render_pane_chrome(
        &mut self,
        tree: &crate::forme::tree::GraphTree<N>,
        rects: &HashMap<N, Rect>,
        ctx: &mut Self::Ctx,
    ) -> Self::Out;
}
