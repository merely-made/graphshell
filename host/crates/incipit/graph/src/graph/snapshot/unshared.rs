use super::super::*;
use super::to::{persisted_coupling, persisted_field, persisted_node};
use crate::persistence::{
    PersistedCoupling, PersistedEdge, PersistedField, PersistedNode, PersistedResourceRecord,
};
use mere::model::Shared;
use petgraph::stable_graph::{EdgeIndex, NodeIndex, StableGraph};
use petgraph::visit::{EdgeIndexable, NodeIndexable};
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum StateEntry<'a> {
    Node(PersistedNode),
    Field(PersistedField),
    Coupling(PersistedCoupling),
    Resource(Option<PersistedResourceRecord>),
    ResourcePair(Vec<PersistedEdge>),
    ImportRecords(&'a [ImportRecord]),
    Navigation(&'a SharedNavigationMemory),
    Facets(Option<&'a periplus::NodeFacets>),
}

#[derive(Debug)]
pub enum Unshared<'a> {
    Entries(Vec<(StateEntry<'a>, StateEntry<'a>)>),
    Differ(&'static str),
    Whole(&'static str),
}

type Walk<T> = Result<T, Unshared<'static>>;

impl Graph {
    pub fn unshared_state<'a>(&'a self, other: &'a Graph) -> Unshared<'a> {
        let mut pairs = Vec::new();
        let walked = (|| {
            surface_nodes(self, other, &mut pairs)?;
            surface_edges(self, other)?;
            if !Shared::ptr_eq(&self.import_records, &other.import_records) {
                pairs.push((
                    StateEntry::ImportRecords(&self.import_records),
                    StateEntry::ImportRecords(&other.import_records),
                ));
            }
            keyed(&self.fields, &other.fields, &mut pairs, |f| {
                StateEntry::Field(persisted_field(f))
            })?;
            keyed(&self.couplings, &other.couplings, &mut pairs, |c| {
                StateEntry::Coupling(persisted_coupling(c))
            })?;
            if !Shared::ptr_eq(&self.nav, &other.nav) {
                pairs.push((
                    StateEntry::Navigation(&self.nav),
                    StateEntry::Navigation(&other.nav),
                ));
            }
            resources(self, other, &mut pairs)?;
            resource_edges(self, other, &mut pairs)?;
            if *self.shown_resources != *other.shown_resources {
                return Err(Unshared::Differ("shown resources"));
            }
            for id in self.facets.unshared_nodes(&other.facets) {
                pairs.push((
                    StateEntry::Facets(self.facets.facets_of(id)),
                    StateEntry::Facets(other.facets.facets_of(id)),
                ));
            }
            Ok(())
        })();
        match walked {
            Ok(()) => Unshared::Entries(pairs),
            Err(verdict) => verdict,
        }
    }
}

fn surface_nodes<'a>(
    a: &'a Graph,
    b: &'a Graph,
    pairs: &mut Vec<(StateEntry<'a>, StateEntry<'a>)>,
) -> Walk<()> {
    if a.inner.node_count() != b.inner.node_count() {
        return Err(Unshared::Differ("Surface node count"));
    }
    for ((_, x), (_, y)) in a.inner.nodes().zip(b.inner.nodes()) {
        if !Shared::ptr_eq(x, y) {
            pairs.push((
                StateEntry::Node(persisted_node(x)),
                StateEntry::Node(persisted_node(y)),
            ));
        }
    }
    Ok(())
}

fn same_identity<N: periplus::Identified, E>(
    a: &StableGraph<Shared<N>, Shared<E>>,
    b: &StableGraph<Shared<N>, Shared<E>>,
) -> bool {
    (0..a.node_bound().max(b.node_bound())).all(|i| {
        match (
            a.node_weight(NodeIndex::new(i)),
            b.node_weight(NodeIndex::new(i)),
        ) {
            (None, None) => true,
            (Some(x), Some(y)) => Shared::ptr_eq(x, y) || x.id() == y.id(),
            _ => false,
        }
    })
}

fn unshared_edge_slots<E>(
    a: &StableGraph<impl Sized, Shared<E>>,
    b: &StableGraph<impl Sized, Shared<E>>,
) -> Vec<EdgeIndex> {
    (0..a.edge_bound().max(b.edge_bound()))
        .map(EdgeIndex::new)
        .filter(|&k| match (a.edge_weight(k), b.edge_weight(k)) {
            (None, None) => false,
            (Some(x), Some(y)) => {
                !Shared::ptr_eq(x, y) || a.edge_endpoints(k) != b.edge_endpoints(k)
            },
            _ => true,
        })
        .collect()
}

fn surface_edges(a: &Graph, b: &Graph) -> Walk<()> {
    let (ga, gb) = (a.inner.inner(), b.inner.inner());
    let slots = unshared_edge_slots(ga, gb);
    if slots.is_empty() {
        return Ok(());
    }
    if !same_identity(ga, gb) {
        return Err(Unshared::Whole("Surface node slots changed identity"));
    }
    let keys = |graph: &Graph| {
        let g = graph.inner.inner();
        let mut keys: Vec<Vec<u8>> = slots
            .iter()
            .filter_map(|&k| {
                let (from, to) = g.edge_endpoints(k)?;
                let edge = graph.persisted_edge(from, to, g.edge_weight(k)?);
                Some(serde_json::to_vec(&edge).expect("persisted surface edge encodes"))
            })
            .collect();
        keys.sort();
        keys
    };
    if keys(a) == keys(b) {
        Ok(())
    } else {
        Err(Unshared::Whole("unshared Surface edges sort apart"))
    }
}

fn keyed<'a, T>(
    a: &'a BTreeMap<Uuid, Shared<T>>,
    b: &'a BTreeMap<Uuid, Shared<T>>,
    pairs: &mut Vec<(StateEntry<'a>, StateEntry<'a>)>,
    entry: impl Fn(&T) -> StateEntry<'a>,
) -> Walk<()> {
    if a.len() != b.len() {
        return Err(Unshared::Differ("a keyed store's size"));
    }
    for ((ka, x), (kb, y)) in a.iter().zip(b) {
        if ka != kb {
            return Err(Unshared::Differ("a keyed store's keys"));
        }
        if !Shared::ptr_eq(x, y) {
            pairs.push((entry(x), entry(y)));
        }
    }
    Ok(())
}

fn resources<'a>(
    a: &'a Graph,
    b: &'a Graph,
    pairs: &mut Vec<(StateEntry<'a>, StateEntry<'a>)>,
) -> Walk<()> {
    if a.resources.node_count() != b.resources.node_count() {
        return Err(Unshared::Differ("Resource count"));
    }
    let mut facets = a.resources.facets().unshared_nodes(b.resources.facets());
    facets.sort_unstable();
    for ((_, x), (_, y)) in a.resources.nodes().zip(b.resources.nodes()) {
        if !Shared::ptr_eq(x, y) || facets.binary_search(&&x.id()).is_ok() {
            pairs.push((
                StateEntry::Resource(a.resources.resource_record(x.id())),
                StateEntry::Resource(b.resources.resource_record(y.id())),
            ));
        }
    }
    Ok(())
}

fn resource_edges<'a>(
    a: &'a Graph,
    b: &'a Graph,
    pairs: &mut Vec<(StateEntry<'a>, StateEntry<'a>)>,
) -> Walk<()> {
    let (ga, gb) = (a.resources.inner(), b.resources.inner());
    let slots = unshared_edge_slots(ga, gb);
    if slots.is_empty() {
        return Ok(());
    }
    if !same_identity(ga, gb) {
        return Err(Unshared::Whole("Resource slots changed identity"));
    }
    let mut ends = std::collections::BTreeSet::new();
    for k in slots {
        for g in [ga, gb] {
            if let Some((from, to)) = g.edge_endpoints(k) {
                ends.insert((g[from].id(), g[to].id()));
            }
        }
    }
    for (from, to) in ends {
        pairs.push((
            StateEntry::ResourcePair(a.persisted_resource_edges_between(from, to)),
            StateEntry::ResourcePair(b.persisted_resource_edges_between(from, to)),
        ));
    }
    Ok(())
}
