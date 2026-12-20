use super::*;
use kernel::persistence::{EdgeRecord, PersistedSurfaceEdge};
use kernel::persistence::{GraphSnapshot, PersistedShownResource};
use mere::model::PersistedEdge;
use mere::model::coverage::CoverageLayer;
use mere::model::resource::ResourceNode;
use muniment::WriteOp;
use std::collections::HashMap;

struct NodeLinks<'a> {
    snapshot: &'a GraphSnapshot,
    lookup: Lookup<'a>,
}
enum Lookup<'a> {
    Maps {
        edges: HashMap<&'a str, Vec<usize>>,
        resource_edges: HashMap<&'a str, Vec<usize>>,
        shown: HashMap<&'a str, &'a PersistedShownResource>,
    },
    #[cfg(test)]
    Scan,
}
fn indexed_links(snapshot: &GraphSnapshot) -> NodeLinks<'_> {
    let mut shown = HashMap::new();
    for binding in &snapshot.shown_resources {
        shown.entry(binding.surface_id.as_str()).or_insert(binding);
    }
    let lookup = Lookup::Maps {
        edges: by_endpoint(&snapshot.edges),
        resource_edges: by_endpoint(&snapshot.resource_edges),
        shown,
    };
    NodeLinks { snapshot, lookup }
}
#[cfg(test)]
fn scanned_links(snapshot: &GraphSnapshot) -> NodeLinks<'_> {
    NodeLinks {
        snapshot,
        lookup: Lookup::Scan,
    }
}
impl<'a> NodeLinks<'a> {
    fn surface_edges(&self, id: &str) -> Vec<(usize, PersistedSurfaceEdge)> {
        match &self.lookup {
            Lookup::Maps { edges, .. } => listed(&self.snapshot.edges, edges, id),
            #[cfg(test)]
            Lookup::Scan => scanned(&self.snapshot.edges, id),
        }
    }
    fn resource_edges(&self, id: &str) -> Vec<(usize, PersistedEdge)> {
        match &self.lookup {
            Lookup::Maps { resource_edges, .. } => {
                listed(&self.snapshot.resource_edges, resource_edges, id)
            },
            #[cfg(test)]
            Lookup::Scan => scanned(&self.snapshot.resource_edges, id),
        }
    }
    fn shown(&self, id: &str) -> Option<&'a PersistedShownResource> {
        match &self.lookup {
            Lookup::Maps { shown, .. } => shown.get(id).copied(),
            #[cfg(test)]
            Lookup::Scan => self
                .snapshot
                .shown_resources
                .iter()
                .find(|b| b.surface_id == id),
        }
    }
}
fn by_endpoint<E: EdgeRecord>(edges: &[E]) -> HashMap<&str, Vec<usize>> {
    let mut map: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, edge) in edges.iter().map(EdgeRecord::edge).enumerate() {
        map.entry(edge.from_node_id.as_str()).or_default().push(i);
        if edge.to_node_id != edge.from_node_id {
            map.entry(edge.to_node_id.as_str()).or_default().push(i);
        }
    }
    map
}
fn listed<E: Clone>(edges: &[E], index: &HashMap<&str, Vec<usize>>, id: &str) -> Vec<(usize, E)> {
    index
        .get(id)
        .map(|at| at.iter().map(|&i| (i, edges[i].clone())).collect())
        .unwrap_or_default()
}
#[cfg(test)]
fn scanned<E: EdgeRecord + Clone>(edges: &[E], id: &str) -> Vec<(usize, E)> {
    edges
        .iter()
        .enumerate()
        .filter(|(_, e)| e.edge().from_node_id == id || e.edge().to_node_id == id)
        .map(|(i, e)| (i, e.clone()))
        .collect()
}
pub(crate) fn refuse_residency_limited(graph: &Graph) -> Result<(), StoreError> {
    if graph
        .known_coverage()
        .limits
        .iter()
        .any(|l| l.layer == CoverageLayer::Residency)
    {
        return Err(fail(
            "cannot publish a residency-limited view as complete truth",
        ));
    }
    Ok(())
}
#[cfg(test)]
thread_local! {
    pub(crate) static PREPARES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
pub struct PreparedGraphPublication {
    ops: Vec<WriteOp>,
    generation: String,
    catalog: Catalog,
}
impl PreparedGraphPublication {
    pub(super) fn into_parts(self) -> (Vec<WriteOp>, String, Catalog) {
        (self.ops, self.generation, self.catalog)
    }
    pub fn ops(&self) -> &[WriteOp] {
        &self.ops
    }
    pub fn generation(&self) -> &str {
        &self.generation
    }
    pub fn record_digest(&self, address: GraphAddress) -> Option<&str> {
        self.catalog.row(address).map(|row| row.hash.as_str())
    }
    pub fn shown_resource(&self, surface: Uuid) -> Option<Uuid> {
        self.catalog.row(GraphAddress::Surface(surface))?.shown
    }
}
impl<B: crate::graph_session::LegacyTransactionBackend> AddressableGraphStore<B> {
    pub async fn write_recorded_graph(&self, graph: &Graph) -> Result<String, StoreError> {
        let prepared = self.prepare_recorded_graph(graph)?;
        let generation = prepared.generation.clone();
        self.commit_staged(self.stage(prepared)).await?;
        Ok(generation)
    }
}
impl<B: Backend> AddressableGraphStore<B> {
    pub fn prepare_recorded_graph(
        &self,
        graph: &Graph,
    ) -> Result<PreparedGraphPublication, StoreError> {
        self.prepare_with(graph, indexed_links, VERSION)
    }
    fn prepare_with(
        &self,
        graph: &Graph,
        links: for<'a> fn(&'a GraphSnapshot) -> NodeLinks<'a>,
        version: u8,
    ) -> Result<PreparedGraphPublication, StoreError> {
        refuse_residency_limited(graph)?;
        #[cfg(test)]
        PREPARES.with(|count| count.set(count.get() + 1));
        let snapshot = graph.to_snapshot_at(0);
        let mut loaded =
            Graph::try_from_recorded_snapshot(&snapshot).map_err(|e| fail(e.to_string()))?;
        loaded
            .install_facets(graph.facets().clone())
            .map_err(|e| fail(e.to_string()))?;
        let mut catalog = Catalog {
            version,
            globals: snapshot.clone(),
            entries: vec![],
            navigation: NavigationIndex {
                entries: vec![],
                visits: vec![],
                owners: vec![],
                identities: vec![],
                digest: hash(&encode(snapshot.navigation.snapshot())?),
            },
            orphan_facets: graph.facets().clone(),
            pending: PendingIndex {
                retention: graph.pending_link_state().retention,
                owners: vec![],
            },
            index: Default::default(),
            trees: Default::default(),
        };
        catalog.globals.nodes.clear();
        catalog.globals.edges.clear();
        catalog.globals.resources.clear();
        catalog.globals.resource_edges.clear();
        catalog.globals.shown_resources.clear();
        catalog.globals.navigation = Default::default();
        let links = links(&snapshot);
        let mut ops = vec![];
        for node in &snapshot.nodes {
            let id = Uuid::parse_str(&node.node_id).map_err(|e| fail(e.to_string()))?;
            catalog.orphan_facets.remove_node(&id);
            let facets = graph
                .facets()
                .facets_of(&id)
                .map(|f| {
                    f.iter()
                        .map(|(k, v)| (k.as_str().to_owned(), v.clone()))
                        .collect()
                })
                .unwrap_or_default();
            let edges = links.surface_edges(&node.node_id);
            let row = IndexRow {
                address: GraphAddress::Surface(id),
                hash: String::new(),
                shown: links
                    .shown(&node.node_id)
                    .map(|b| Uuid::parse_str(&b.resource_id))
                    .transpose()
                    .map_err(|e| fail(e.to_string()))?,
                pinned: graph
                    .get_node_key_by_id(id)
                    .and_then(|k| graph.node_is_pinned(k))
                    .unwrap_or(false),
                declaration: false,
            };
            self.append_node(
                &mut catalog,
                &mut ops,
                row,
                StoredNodeV1::Surface {
                    node: node.clone(),
                    facets,
                    edges,
                },
            )?;
        }
        for record in &snapshot.resources {
            let id = ResourceNode::for_term(&record.canonical_iri).id();
            let edges = links.resource_edges(&id.to_string());
            let declaration = record.facets.iter().any(|f| {
                f.facet == mere::model::predicate_declarations::PREDICATE_DECLARATIONS_FACET
            });
            self.append_node(
                &mut catalog,
                &mut ops,
                IndexRow {
                    address: GraphAddress::Resource(id),
                    hash: String::new(),
                    shown: None,
                    pinned: false,
                    declaration,
                },
                StoredNodeV1::Resource {
                    record: record.clone(),
                    edges,
                },
            )?;
        }
        pending::write(
            self,
            &graph.retained_pending_link_state(),
            &mut catalog.pending,
            &mut ops,
        )?;
        navigation::write(
            self,
            snapshot.navigation.snapshot(),
            &mut catalog.navigation,
            &mut ops,
        )?;
        let bytes = if version >= 3 {
            super::tree::store_catalog(self, &mut catalog, &mut ops)?
        } else {
            encode(&catalog)?
        };
        let generation = hash(&bytes);
        ops.push(WriteOp::Put {
            key: self.key(&format!("catalog/{generation}")),
            value: bytes,
        });
        ops.push(WriteOp::Put {
            key: self.key("head"),
            value: encode(&generation)?,
        });
        Ok(PreparedGraphPublication {
            ops,
            generation,
            catalog,
        })
    }
    fn append_node(
        &self,
        catalog: &mut Catalog,
        ops: &mut Vec<WriteOp>,
        mut row: IndexRow,
        node: StoredNodeV1,
    ) -> Result<(), StoreError> {
        #[cfg(test)]
        let bytes = if catalog.version == 1 {
            encode(&node)?
        } else {
            encode(&StoredNode::from(node))?
        };
        #[cfg(not(test))]
        let bytes = encode(&StoredNode::from(node))?;
        row.hash = hash(&bytes);
        ops.push(WriteOp::Put {
            key: self.record_key(row.address, &row.hash),
            value: bytes,
        });
        catalog.entries.push(row);
        Ok(())
    }
}
#[cfg(test)]
#[path = "edge_tests.rs"]
mod edge_tests;
#[cfg(test)]
#[path = "write_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "tree_tests.rs"]
mod tree_tests;
