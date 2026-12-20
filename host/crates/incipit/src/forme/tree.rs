use crate::forme::MemberId;
use crate::forme::subgraph::{SubgraphId, SubgraphRef};
use crate::forme::layout::LayoutMode;
use crate::forme::lens::ProjectionLens;
use crate::forme::member::MemberEntry;
use crate::forme::topology::TreeTopology;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(bound = "")]
pub struct GraphTree<N: MemberId> {
    members: HashMap<N, MemberEntry<N>>,

    topology: TreeTopology<N>,

    subgraphs: Vec<SubgraphRef<N>>,

    active_lens: ProjectionLens,

    active: Option<N>,
    expanded: HashSet<N>,
    scroll_anchor: Option<N>,

    layout_mode: LayoutMode,
}

impl<N: MemberId> GraphTree<N> {

    pub fn new(layout: LayoutMode, lens: ProjectionLens) -> Self {
        Self {
            members: HashMap::new(),
            topology: TreeTopology::new(),
            subgraphs: Vec::new(),
            active_lens: lens,
            active: None,
            expanded: HashSet::new(),
            scroll_anchor: None,
            layout_mode: layout,
        }
    }

    pub fn from_members(
        members: Vec<(N, MemberEntry<N>)>,
        topology: TreeTopology<N>,
        subgraphs: Vec<SubgraphRef<N>>,
        layout: LayoutMode,
        lens: ProjectionLens,
    ) -> Self {
        Self {
            members: members.into_iter().collect(),
            topology,
            subgraphs,
            active_lens: lens,
            active: None,
            expanded: HashSet::new(),
            scroll_anchor: None,
            layout_mode: layout,
        }
    }

    pub fn contains(&self, member: &N) -> bool {
        self.members.contains_key(member)
    }

    pub fn get(&self, member: &N) -> Option<&MemberEntry<N>> {
        self.members.get(member)
    }

    pub fn get_mut(&mut self, member: &N) -> Option<&mut MemberEntry<N>> {
        self.members.get_mut(member)
    }

    pub fn member_count(&self) -> usize {
        self.members.len()
    }

    pub fn active_count(&self) -> usize {
        self.members.values().filter(|e| e.is_active()).count()
    }

    pub fn warm_count(&self) -> usize {
        self.members.values().filter(|e| e.is_warm()).count()
    }

    pub fn cold_count(&self) -> usize {
        self.members.values().filter(|e| e.is_cold()).count()
    }

    pub fn members(&self) -> impl Iterator<Item = (&N, &MemberEntry<N>)> {
        self.members.iter()
    }

    pub fn topology(&self) -> &TreeTopology<N> {
        &self.topology
    }

    pub fn topology_mut(&mut self) -> &mut TreeTopology<N> {
        &mut self.topology
    }

    pub fn parent_of(&self, member: &N) -> Option<&N> {
        self.topology.parent_of(member)
    }

    pub fn children_of(&self, member: &N) -> &[N] {
        self.topology.children_of(member)
    }

    pub fn depth_of(&self, member: &N) -> usize {
        self.topology.depth_of(member)
    }

    pub fn subgraphs(&self) -> &[SubgraphRef<N>] {
        &self.subgraphs
    }

    pub fn subgraphs_mut(&mut self) -> &mut Vec<SubgraphRef<N>> {
        &mut self.subgraphs
    }

    pub fn add_subgraph(&mut self, subgraph: SubgraphRef<N>) {
        self.subgraphs.push(subgraph);
    }

    pub fn subgraph_of(&self, member: &N) -> Option<&SubgraphRef<N>> {
        let entry = self.members.get(member)?;
        let gid = entry.subgraph_membership.first()?;
        self.subgraphs.iter().find(|g| g.id == *gid)
    }

    pub fn subgraph_members(&self, id: SubgraphId) -> Vec<&N> {
        self.members
            .iter()
            .filter(|(_, entry)| entry.subgraph_membership.contains(&id))
            .map(|(n, _)| n)
            .collect()
    }

    pub fn active_lens(&self) -> &ProjectionLens {
        &self.active_lens
    }

    pub fn layout_mode(&self) -> LayoutMode {
        self.layout_mode
    }

    pub fn active(&self) -> Option<&N> {
        self.active.as_ref()
    }

    pub fn is_expanded(&self, member: &N) -> bool {
        self.expanded.contains(member)
    }

    pub fn expanded_members(&self) -> impl Iterator<Item = &N> {
        self.expanded.iter()
    }

    pub fn scroll_anchor(&self) -> Option<&N> {
        self.scroll_anchor.as_ref()
    }
}

mod actions;
mod layout;
#[cfg(test)]
mod tests;
