use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use kernel::graph::{Graph, NodeKey};
#[cfg(feature = "meaning")]
use seiche::catalog::MeaningGroups;
use seiche::catalog::{Channels, LawInputs};

#[cfg(test)]
use crate::canvas::seiche_bridge::visible_relation_edges;
use crate::canvas::seiche_bridge::visible_relation_edges_with_assertion_hides;
use crate::signals::physics::{PhysicsView, PhysicsViewKey};
use crate::signals::{ChannelRegistry, ClusterSet};

struct RegistryChannels<'a> {
    registry: &'a ChannelRegistry,
    key: PhysicsViewKey,
}

impl RegistryChannels<'_> {
    fn view<'v>(&self, nodes: &'v [NodeKey], edges: &'v [(NodeKey, NodeKey)]) -> PhysicsView<'v> {
        PhysicsView {
            key: self.key,
            nodes,
            edges,
        }
    }
}

impl Channels for RegistryChannels<'_> {
    fn mass_degree(&self, nodes: &[NodeKey], edges: &[(NodeKey, NodeKey)]) -> Vec<(NodeKey, f32)> {
        self.registry.mass_degree(self.view(nodes, edges))
    }

    fn mass_pagerank(
        &self,
        nodes: &[NodeKey],
        edges: &[(NodeKey, NodeKey)],
    ) -> Vec<(NodeKey, f32)> {
        self.registry.mass_pagerank(self.view(nodes, edges))
    }

    fn groups_coloring(
        &self,
        nodes: &[NodeKey],
        edges: &[(NodeKey, NodeKey)],
    ) -> Vec<(NodeKey, u32)> {
        self.registry.groups_coloring(self.view(nodes, edges))
    }

    fn groups_component(
        &self,
        nodes: &[NodeKey],
        edges: &[(NodeKey, NodeKey)],
    ) -> Vec<(NodeKey, u32)> {
        self.registry.groups_component(self.view(nodes, edges))
    }

    fn groups_degree(
        &self,
        nodes: &[NodeKey],
        edges: &[(NodeKey, NodeKey)],
    ) -> Vec<(NodeKey, u32)> {
        self.registry.groups_degree(self.view(nodes, edges))
    }

    fn depth_roots(&self, nodes: &[NodeKey], edges: &[(NodeKey, NodeKey)]) -> Vec<(NodeKey, u32)> {
        self.registry.depth_roots(self.view(nodes, edges))
    }

    fn depth_layers(&self, nodes: &[NodeKey], edges: &[(NodeKey, NodeKey)]) -> Vec<(NodeKey, u32)> {
        self.registry.depth_layers(self.view(nodes, edges))
    }

    fn depth_focus(
        &self,
        nodes: &[NodeKey],
        edges: &[(NodeKey, NodeKey)],
        focus: NodeKey,
    ) -> Vec<(NodeKey, u32)> {
        self.registry.depth_focus(self.view(nodes, edges), focus)
    }

    fn edges_spanning(
        &self,
        nodes: &[NodeKey],
        edges: &[(NodeKey, NodeKey)],
    ) -> Vec<(NodeKey, NodeKey)> {
        self.registry.edges_spanning(self.view(nodes, edges))
    }

    fn distances_hops(
        &self,
        nodes: &[NodeKey],
        edges: &[(NodeKey, NodeKey)],
    ) -> Vec<(NodeKey, NodeKey, f32)> {
        self.registry.distances_hops(self.view(nodes, edges))
    }
}

fn cluster_groups(clusters: &ClusterSet) -> Vec<(NodeKey, u32)> {
    let mut groups = Vec::new();
    for (i, cluster) in clusters.clusters.iter().enumerate() {
        for &member in &cluster.members {
            groups.push((member, i as u32));
        }
    }
    groups
}

#[cfg(test)]
pub(crate) fn law_inputs_over<'a>(
    graph: &Graph,
    hidden_edges: &HashSet<crate::canvas::EdgeCell>,
    clusters: Option<&ClusterSet>,
    sites: Option<&'a HashMap<NodeKey, String>>,
) -> LawInputs<'a> {
    law_inputs_with_edges(
        graph,
        visible_relation_edges(graph, hidden_edges),
        clusters,
        sites,
    )
}

pub(crate) fn law_inputs_without_relation_edges<'a>(
    graph: &Graph,
    clusters: Option<&ClusterSet>,
    sites: Option<&'a HashMap<NodeKey, String>>,
) -> LawInputs<'a> {
    law_inputs_with_edges(graph, Vec::new(), clusters, sites)
}

fn law_inputs_with_edges<'a>(
    graph: &Graph,
    edges: Vec<(NodeKey, NodeKey)>,
    clusters: Option<&ClusterSet>,
    sites: Option<&'a HashMap<NodeKey, String>>,
) -> LawInputs<'a> {
    let sites = match sites {
        Some(sites) => Cow::Borrowed(sites),
        None => Cow::Owned(
            graph
                .nodes()
                .map(|(key, node)| (key, crate::canvas::channels::site_of(node).to_string()))
                .collect(),
        ),
    };
    LawInputs::from_parts(
        graph.nodes().map(|(key, _)| key).collect(),
        edges,
        HashMap::new(),
    )
    .with_sites(sites)
    .with_clusters(clusters.map(|set| Cow::Owned(cluster_groups(set))))
}

pub(crate) fn with_occurrence_edges<'a>(
    inputs: LawInputs<'a>,
    edges: Option<&[(NodeKey, NodeKey)]>,
) -> LawInputs<'a> {
    match edges {
        Some(edges) => inputs.with_edges(edges.to_vec()),
        None => inputs,
    }
}

pub(crate) fn with_link_hides<'a>(
    inputs: LawInputs<'a>,
    graph: &Graph,
    hidden_edges: &HashSet<crate::canvas::EdgeCell>,
    hidden_links: &HashSet<scenograph::link::LinkKey>,
    hidden_assertions: &HashSet<String>,
) -> LawInputs<'a> {
    inputs.with_edges(visible_relation_edges_with_assertion_hides(
        graph,
        hidden_edges,
        hidden_links,
        hidden_assertions,
    ))
}

#[cfg(feature = "meaning")]
pub(crate) fn with_meaning<'a>(
    inputs: LawInputs<'a>,
    snapshot: Option<&'a crate::canvas::meaning::MeaningSnapshot>,
) -> LawInputs<'a> {
    inputs.with_meaning(snapshot.map(|snapshot| MeaningGroups {
        groups: Cow::Borrowed(&snapshot.groups),
        unknown: snapshot.clusters.clusters.len() as u32,
    }))
}

#[cfg(not(feature = "meaning"))]
pub(crate) fn with_meaning<'a>(
    inputs: LawInputs<'a>,
    _snapshot: Option<&'a crate::canvas::meaning::MeaningSnapshot>,
) -> LawInputs<'a> {
    inputs.with_meaning(None)
}

pub(crate) fn with_registry<'a>(
    inputs: LawInputs<'a>,
    registry: &'a ChannelRegistry,
    key: PhysicsViewKey,
) -> LawInputs<'a> {
    inputs.with_channels(Box::new(RegistryChannels { registry, key }))
}
