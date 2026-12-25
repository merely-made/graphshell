use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DropEffect {
    Stack,
    Split(workbench::Edge),
    Add,
}
impl DropEffect {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stack => "Stack as tabs",
            Self::Split(workbench::Edge::Left) => "Split left",
            Self::Split(workbench::Edge::Right) => "Split right",
            Self::Split(workbench::Edge::Top) => "Split above",
            Self::Split(workbench::Edge::Bottom) => "Split below",
            Self::Add => "Add to Forme",
        }
    }
    pub fn preview_bounds(self, [x, y, r, b]: [f32; 4]) -> [f32; 4] {
        match self {
            Self::Split(workbench::Edge::Left) => [x, y, x + (r - x) / 2., b],
            Self::Split(workbench::Edge::Right) => [x + (r - x) / 2., y, r, b],
            Self::Split(workbench::Edge::Top) => [x, y, r, y + (b - y) / 2.],
            Self::Split(workbench::Edge::Bottom) => [x, y + (b - y) / 2., r, b],
            _ => [x, y, r, b],
        }
    }
}
pub struct DropProposal<P = NoPreferences> {
    pub workspace: FormeWorkspace<P>,
    pub bounds: [f32; 4],
    pub effect: DropEffect,
}

impl<P: WorkspacePreferences + Serialize + for<'de> Deserialize<'de>> FormeSession<P> {
    pub fn edge_preview_candidate(
        &self,
        owner: Uuid,
        moving: Uuid,
        target: Uuid,
        edge: workbench::Edge,
        graph: &Graph,
    ) -> Result<FormeWorkspace<P>, String> {
        self.idle()?;
        if !self.editing() {
            return Err("Unlock the forme to preview a move".into());
        }
        self.view().validate(owner)?;
        let mut candidate = self.view().clone();
        let tile = candidate
            .tile_for_member(moving)
            .ok_or("unknown moving access")?;
        let to = candidate
            .tile_for_member(target)
            .ok_or("unknown target access")?;
        candidate.event(
            workbench::TileEvent::Dragged {
                tile,
                to: workbench::DropTarget::Edge { tile: to, edge },
            },
            graph,
        )?;
        candidate.project_region(owner, graph)?;
        Ok(candidate)
    }
    pub fn drop_preview(
        &self,
        member: Uuid,
        point: (f32, f32),
        graph: &Graph,
    ) -> Result<Option<FormeWorkspace<P>>, String> {
        Ok(self
            .drop_proposal(member, point, graph)?
            .map(|p| p.workspace))
    }
    pub fn drop_proposal(
        &self,
        member: Uuid,
        point: (f32, f32),
        graph: &Graph,
    ) -> Result<Option<DropProposal<P>>, String> {
        self.idle()?;
        if !self.editing() {
            return Err("Unlock the forme to drag tile handles".into());
        }
        if !point.0.is_finite() || !point.1.is_finite() {
            return Err("Invalid drop position".into());
        }
        let region = self.view().view_region();
        let [left, top, right, bottom] = region.bounds;
        if point.0 < left || point.0 > right || point.1 < top || point.1 > bottom {
            return Ok(None);
        }
        let mut next = self.view().clone();
        next.open_view(member, graph)?;
        let mut bounds = region.bounds;
        let mut effect = DropEffect::Add;
        let target = region.cells.iter().find(|cell| {
            let [x, y, r, b] = region.cell_world_bounds(cell);
            graph
                .get_node_by_id(next.document_for_view(cell.member))
                .is_some()
                && cell.member != member
                && point.0 >= x
                && point.0 <= r
                && point.1 >= y
                && point.1 <= b
        });
        if let Some(cell) = target {
            let [x, y, r, b] = region.cell_world_bounds(cell);
            bounds = [x, y, r, b];
            let (u, v) = ((point.0 - x) / (r - x), (point.1 - y) / (b - y));
            use workbench::{DropTarget, Edge, TileEvent, TilePath};
            let edges = [
                (u, Edge::Left),
                (1. - u, Edge::Right),
                (v, Edge::Top),
                (1. - v, Edge::Bottom),
            ];
            let (distance, edge) = edges
                .into_iter()
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .unwrap();
            let to = if distance < 0.25 {
                effect = DropEffect::Split(edge);
                DropTarget::Edge {
                    tile: next
                        .tile_for_member(cell.member)
                        .ok_or("unknown drop cell")?,
                    edge,
                }
            } else {
                effect = DropEffect::Stack;
                let stack = next
                    .geometry
                    .as_ref()
                    .and_then(|g| stack_path(g, cell.member))
                    .ok_or("unknown tab group")?;
                DropTarget::Stack {
                    stack: TilePath(stack),
                    index: usize::MAX,
                }
            };
            next.event(
                TileEvent::Dragged {
                    tile: next.tile_for_member(member).ok_or("unknown handle")?,
                    to,
                },
                graph,
            )?;
        } else if self.view().members().contains(&member) {
            return Ok(None);
        }
        next.validate(next.document.graph_id)?;
        Ok(Some(DropProposal {
            workspace: next,
            bounds,
            effect,
        }))
    }
}
fn stack_path(geometry: &TreeGeometry, member: Uuid) -> Option<Vec<usize>> {
    match geometry {
        TreeGeometry::Stack { members, .. } => members.contains(&member).then(Vec::new),
        TreeGeometry::Split { children, .. } => {
            children.iter().enumerate().find_map(|(index, branch)| {
                let mut path = stack_path(&branch.node, member)?;
                path.insert(0, index);
                Some(path)
            })
        },
    }
}
