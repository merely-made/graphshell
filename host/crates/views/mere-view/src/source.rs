use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use kernel::graph::{Graph, RelationKey};
use uuid::Uuid;

use crate::model::{GraphModel, NodeEntry, NodeState, Provenance, RelationEntry};

pub const SAVED_SCENE_LAYOUT: &str = "scene.saved";

#[derive(Clone)]
pub struct GraphSource {
    pub graph: Arc<Graph>,
    pub stamp: u64,
    pub read_only: bool,
    pub container: Option<Uuid>,
    /// Replace the provider or advance the source stamp when available assets change.
    #[cfg(feature = "front-canvas")]
    pub faces: Option<Arc<dyn cartography::canvas::saved_faces::FaceProvider>>,
}

impl GraphSource {
    pub fn new(graph: Graph, stamp: u64, read_only: bool) -> Self {
        Self {
            graph: Arc::new(graph),
            stamp,
            read_only,
            container: None,
            #[cfg(feature = "front-canvas")]
            faces: None,
        }
    }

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

    pub fn graph_model(&self) -> GraphModel {
        GraphModel::from_graph(&self.graph)
    }

    pub(crate) fn same_scene(&self, other: &Self) -> bool {
        self.stamp == other.stamp
            && self.read_only == other.read_only
            && self.container == other.container
    }
}

impl PartialEq for GraphSource {
    fn eq(&self, other: &Self) -> bool {
        #[cfg(feature = "front-canvas")]
        match (&self.faces, &other.faces) {
            (Some(a), Some(b)) if Arc::ptr_eq(a, b) => {},
            (None, None) => {},
            _ => return false,
        }
        self.same_scene(other)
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
            let (Some(from), Some(to)) =
                (graph.get_node(relation.from), graph.get_node(relation.to))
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
