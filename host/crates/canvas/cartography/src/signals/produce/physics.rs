use kernel::graph::NodeKey;

pub use seiche::catalog::algo::{
    component_groups, coloring_groups, degree_bands, focus_depths, hop_distances, layer_depths,
    mass_degree, page_rank_weights, root_depths, spanning_edges,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PhysicsViewKey {
    pub structure: kernel::graph::GraphInputKey,
    pub view: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct PhysicsView<'a> {
    pub key: PhysicsViewKey,
    pub nodes: &'a [NodeKey],
    pub edges: &'a [(NodeKey, NodeKey)],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PhysicsRuns {
    pub mass_degree: u64,
    pub pagerank: u64,
    pub coloring: u64,
    pub components: u64,
    pub degree_bands: u64,
    pub depth_roots: u64,
    pub depth_layers: u64,
    pub depth_focus: u64,
    pub distances: u64,
    pub spanning: u64,
}
