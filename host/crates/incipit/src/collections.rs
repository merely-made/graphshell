use std::collections::{BTreeSet, HashMap};

use kernel::graph::apply::{self, GraphDelta, apply_graph_delta};
use kernel::graph::{
    Graph, GraphInputKey, NodeFacetStore, NodeKey, RelationClaim, RelationKey, RelationRef,
    Retraction,
};
use mere::model::{RelationSelector, SemanticStatement};
use mere::profile::core::{self, ids::REL_CONTAINMENT_COLLECTION_MEMBER as MEMBER};
use periplus::{CLASS_FACET, FacetId};
use uuid::Uuid;

#[cfg(test)]
mod tests;

pub const COLLECTION_CLASS: &str = "graphshell.collection";
pub const ADDRESS_PREFIX: &str = "mere://collection/";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Collection {
    pub id: Uuid,
    pub name: String,
    pub url: String,
    pub members: usize,
}

pub fn clean_name(text: &str) -> Option<String> {
    let name = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!name.is_empty()).then_some(name)
}

pub fn create(graph: &mut Graph, id: Uuid, name: &str) -> Option<NodeKey> {
    let name = clean_name(name)?;
    if graph.get_node_key_by_id(id).is_some() {
        return None;
    }
    let url = format!("{ADDRESS_PREFIX}{id}");
    let key = apply::add_node(graph, Some(id), url, Default::default());
    let (facet, value) = (CLASS_FACET.to_owned(), COLLECTION_CLASS.into());
    apply_graph_delta(graph, GraphDelta::SetNodeFacet { key, facet, value });
    rename(graph, key, &name);
    Some(key)
}

pub fn rename(graph: &mut Graph, collection: NodeKey, name: &str) -> bool {
    let Some(title) = clean_name(name) else {
        return false;
    };
    if graph
        .get_node(collection)
        .is_none_or(|node| node.title == title)
    {
        return false;
    }
    let key = collection;
    apply_graph_delta(graph, GraphDelta::SetNodeTitle { key, title });
    true
}

pub fn add(graph: &mut Graph, collection: NodeKey, page: NodeKey) -> bool {
    if holders(graph, page).contains(&collection) || holds(graph, page, collection) {
        return false;
    }
    apply::assert_relation(graph, collection, page, RelationClaim::of(MEMBER)).is_some()
}

pub fn remove(
    graph: &mut Graph,
    collection: NodeKey,
    page: NodeKey,
    allow: impl FnMut(&SemanticStatement) -> bool,
) -> Retraction {
    let membership = RelationSelector::predicate(core::iri(MEMBER));
    graph.retract_relations_where(collection, page, membership, allow)
}

pub fn members(graph: &Graph, collection: NodeKey) -> Vec<NodeKey> {
    joined(graph.projected_outgoing_relations(collection))
}

pub fn holders(graph: &Graph, page: NodeKey) -> Vec<NodeKey> {
    joined(graph.projected_incoming_relations(page))
}

pub fn is_collection(graph: &Graph, page: NodeKey) -> bool {
    has_class(graph, page, &FacetId::new(CLASS_FACET)) || !members(graph, page).is_empty()
}

fn holds(graph: &Graph, holder: NodeKey, page: NodeKey) -> bool {
    let (mut seen, mut due) = (BTreeSet::from([page]), vec![page]);
    while let Some(at) = due.pop() {
        if at == holder {
            return true;
        }
        due.extend(holders(graph, at).into_iter().filter(|up| seen.insert(*up)));
    }
    false
}

fn joined<'a>(
    relations: impl Iterator<Item = (NodeKey, RelationKey, RelationRef<'a>)>,
) -> Vec<NodeKey> {
    let member = core::iri(MEMBER);
    let mut pages: Vec<_> = relations
        .filter(|(_, _, relation)| relation.has_predicate(member))
        .map(|(page, _, _)| page)
        .collect();
    pages.sort_unstable();
    pages.dedup();
    pages
}

fn has_class(graph: &Graph, page: NodeKey, class: &FacetId) -> bool {
    let held = graph
        .get_node(page)
        .and_then(|node| graph.facets().get(&node.id, class));
    held.and_then(|value| value.as_str()) == Some(COLLECTION_CLASS)
}

#[derive(Default)]
pub struct CollectionIndex {
    read: Option<Read>,
    found: HashMap<Uuid, Collection>,
    listed: Vec<Collection>,
}

struct Read {
    links: GraphInputKey,
    names: GraphInputKey,
    facets: NodeFacetStore,
}

impl CollectionIndex {
    pub fn listed(&self) -> &[Collection] {
        &self.listed
    }

    pub fn get(&self, id: Uuid) -> Option<&Collection> {
        self.found.get(&id)
    }

    pub fn refresh(&mut self, graph: &Graph) -> bool {
        let read = Read {
            links: graph.structural_input_key(),
            names: graph.content_input_key(),
            facets: graph.facets().clone(),
        };
        let touched = self.read.replace(read).and_then(|held| held.touched(graph));
        let class = FacetId::new(CLASS_FACET);
        let changed = match touched {
            Some(pages) => pages.into_iter().fold(false, |changed, id| {
                let now = read_page(graph, id, &class);
                let held = match now.clone() {
                    Some(collection) => self.found.insert(id, collection),
                    None => self.found.remove(&id),
                };
                changed | (held != now)
            }),
            None => {
                let now = graph
                    .nodes()
                    .filter_map(|(_, node)| Some((node.id, read_page(graph, node.id, &class)?)))
                    .collect();
                std::mem::replace(&mut self.found, now) != self.found
            },
        };
        if changed {
            self.listed = self.found.values().cloned().collect();
            self.listed
                .sort_by_cached_key(|collection| (collection.name.to_lowercase(), collection.id));
        }
        changed
    }
}

impl Read {
    fn touched(&self, graph: &Graph) -> Option<BTreeSet<Uuid>> {
        let links = graph.changes_since(self.links)?;
        let names = graph.changes_since(self.names)?;
        let classes = self.facets.unshared_nodes(graph.facets());
        let mut pages: BTreeSet<Uuid> = classes.into_iter().copied().collect();
        pages.extend(links.gone.iter().chain(&names.gone));
        let live = links.touched().into_iter().chain(names.touched());
        pages.extend(live.filter_map(|page| Some(graph.get_node(page)?.id)));
        Some(pages)
    }
}

fn read_page(graph: &Graph, id: Uuid, class: &FacetId) -> Option<Collection> {
    let (key, node) = graph.get_node_by_id(id)?;
    let members = members(graph, key).len();
    (members > 0 || has_class(graph, key, class)).then(|| Collection {
        id,
        name: graph.node_display_label(key),
        url: node.url().to_owned(),
        members,
    })
}
