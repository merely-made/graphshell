use std::collections::{HashMap, VecDeque};

use crate::ImportanceWeights;
use kernel::graph::{Graph, NodeKey};

pub use crate::{AffinityScores, BridgeNodes, Cluster, ClusterSet, Overlay};

mod affinity;
mod bridges;
mod community;
mod importance;
#[cfg(feature = "canvas")]
pub mod physics;
mod producers;
mod registry;
#[cfg(test)]
mod registry_tests;

#[cfg(feature = "canvas")]
pub use physics::{PhysicsRuns, PhysicsView, PhysicsViewKey};
pub use producers::{
    Recency, degree_weights, enumeration_order, radial_rings, recency, spectral_coords,
};
pub use registry::{ChannelRegistry, RegistryRuns};

pub use affinity::*;
pub use bridges::*;
pub use community::*;
pub use importance::*;

pub trait TopologyView {
    fn node_keys(&self) -> impl Iterator<Item = NodeKey> + '_;

    fn neighbors_undirected(&self, key: NodeKey) -> impl Iterator<Item = NodeKey> + '_;
}

impl TopologyView for Graph {
    fn node_keys(&self) -> impl Iterator<Item = NodeKey> + '_ {
        self.nodes().map(|(key, _)| key)
    }

    fn neighbors_undirected(&self, key: NodeKey) -> impl Iterator<Item = NodeKey> + '_ {
        self.projected_neighbors(key)
    }
}

impl<N: periplus::Identified, E> TopologyView for periplus::Graph<N, E> {
    fn node_keys(&self) -> impl Iterator<Item = NodeKey> + '_ {
        self.nodes().map(|(key, _)| key)
    }

    fn neighbors_undirected(&self, key: NodeKey) -> impl Iterator<Item = NodeKey> + '_ {
        periplus::Graph::neighbors_undirected(self, key)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod substrate_tests {
    use super::*;
    use periplus::{Container, Graph as ChartGraph, Recognized, Relation, RelationClass};

    #[test]
    fn structural_signals_run_on_a_generic_chartulary_graph() {
        let mut g: ChartGraph<Container, Relation> = ChartGraph::new();
        let h = g.insert(Container::new("h"));
        for leaf in ["a", "b", "c"] {
            let k = g.insert(Container::new(leaf));
            g.connect(
                k,
                h,
                Relation::new(RelationClass::recognized(Recognized::Cites)),
            );
        }

        let weights = degree_importance(&g);
        let hub = g.key_of(&"h".to_string()).expect("hub present");
        let hub_weight = weights
            .weights
            .iter()
            .find(|(key, _)| *key == hub)
            .map(|(_, weight)| *weight);
        assert_eq!(hub_weight, Some(1.0), "the hub is the most-connected node");

        let _clusters = community_louvain(&g);
        let _affinity = structural_affinity(&g, 0.0);
        let _articulation = articulation_points(&g);
    }
}
