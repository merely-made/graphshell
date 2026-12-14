/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! The graph itself, when the host has it. Every graph view of a mere session
//! is a projection of this one source: the canvas draws it at full fidelity,
//! and [`GraphModel`] is its list and accessibility projection.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use kernel::graph::{Graph, RelationKey};
use uuid::Uuid;

use crate::model::{GraphModel, NodeEntry, NodeState, Provenance, RelationEntry};

/// The layout id that opens the graph on its saved scene: the arrangement,
/// positions, camera and dynamics the session saved on its container node.
pub const SAVED_SCENE_LAYOUT: &str = "scene.saved";

/// A host's graph, hydrated from its session, with how it may be shown.
#[derive(Clone)]
pub struct GraphSource {
    pub graph: Arc<Graph>,
    /// Names the reading: a new graph comes with a new stamp. The view
    /// remounts when it changes, keeping its camera when the scope is the same.
    pub stamp: u64,
    /// The owner disclosed it read-only: nothing the view does writes back.
    pub read_only: bool,
    /// The node carrying the saved scene, when the host knows it; otherwise
    /// the one container the facets hold.
    pub container: Option<Uuid>,
}

impl GraphSource {
    pub fn new(graph: Graph, stamp: u64, read_only: bool) -> Self {
        Self {
            graph: Arc::new(graph),
            stamp,
            read_only,
            container: None,
        }
    }

    /// Whether the graph carries a saved scene this view can open on. Only
    /// the front canvas draws a scene, so without `front-canvas` none is
    /// offered.
    pub fn has_saved_scene(&self) -> bool {
        #[cfg(feature = "front-canvas")]
        return cartography::saved_scene::scene_container(
            self.graph.facets(),
            &self.graph,
            self.container,
        )
        .is_some();
        #[cfg(not(feature = "front-canvas"))]
        false
    }

    /// The list and accessibility projection of this graph.
    pub fn graph_model(&self) -> GraphModel {
        GraphModel::from_graph(&self.graph)
    }
}

impl PartialEq for GraphSource {
    fn eq(&self, other: &Self) -> bool {
        self.stamp == other.stamp
            && self.read_only == other.read_only
            && self.container == other.container
    }
}

impl std::fmt::Debug for GraphSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GraphSource")
            .field("nodes", &self.graph.nodes().count())
            .field("stamp", &self.stamp)
            .field("read_only", &self.read_only)
            .field("container", &self.container)
            .finish()
    }
}

impl GraphModel {
    /// The nodes and relations of `graph`, keyed as a mere route keys them:
    /// a node by its id, a relation by its ends, its stratum and its place
    /// among relations that share both. A relation read in both directions
    /// shows once, as the route shows it.
    pub fn from_graph(graph: &Graph) -> Self {
        let nodes: Vec<NodeEntry> = graph
            .nodes()
            .map(|(key, node)| NodeEntry {
                key: node.id.to_string(),
                label: Some(graph.node_display_label(key))
                    .filter(|label| !label.is_empty())
                    .unwrap_or_else(|| node.id.to_string()),
                state: NodeState::Available,
            })
            .collect();
        let mut shown = HashSet::new();
        let mut places: HashMap<(String, String, &str), usize> = HashMap::new();
        let mut relations = Vec::new();
        for (key, relation) in graph.projected_relations() {
            let (Some(from), Some(to)) = (graph.get_node(relation.from), graph.get_node(relation.to))
            else {
                continue;
            };
            let kind = match key {
                RelationKey::Surface(_) => "link.surface",
                RelationKey::Resource(_) => "link.resource",
            };
            let pair = if from.id <= to.id {
                (from.id, to.id)
            } else {
                (to.id, from.id)
            };
            if !shown.insert((key, pair)) {
                continue;
            }
            let (from, to) = (from.id.to_string(), to.id.to_string());
            let place = places.entry((from.clone(), to.clone(), kind)).or_default();
            relations.push(RelationEntry {
                key: format!("{from}>{to}:{kind}:{place}"),
                from,
                to,
                provenance: Provenance::Other(kind.into()),
            });
            *place += 1;
        }
        Self { nodes, relations }
    }
}
