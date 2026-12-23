use std::collections::HashSet;

use kernel::graph::{Graph, NodeKey, RelationKey, RelationTerm};
use mere::model::SemanticStatement;
use scenograph::link::{LinkKey, LinkStratum};

use super::{Canvas, EdgeCell};

#[derive(Debug, Default)]
pub(crate) struct HideSets {
    pub links: HashSet<LinkKey>,
    pub cells: HashSet<EdgeCell>,
    pub assertions: HashSet<String>,
}

#[derive(Clone, Copy)]
pub(crate) struct Hides<'a> {
    pub links: &'a HashSet<LinkKey>,
    pub cells: &'a HashSet<EdgeCell>,
    pub assertions: &'a HashSet<String>,
}

impl HideSets {
    pub(crate) fn hides(&self) -> Hides<'_> {
        Hides {
            links: &self.links,
            cells: &self.cells,
            assertions: &self.assertions,
        }
    }
}

impl Hides<'_> {
    pub(crate) fn link(&self, graph: &Graph, key: RelationKey, from: NodeKey, to: NodeKey) -> bool {
        !self.links.is_empty()
            && link_key(graph, stratum_of(key), from, to)
                .is_none_or(|link| self.links.contains(&link))
    }

    pub(crate) fn member(
        &self,
        from: NodeKey,
        to: NodeKey,
        statement: Option<&SemanticStatement>,
    ) -> bool {
        statement.is_some_and(|held| self.assertions.contains(&held.statement_id))
            || (!self.cells.is_empty() && self.cells.contains(&cell(from, to, statement)))
    }
}

impl Canvas {
    pub(crate) fn hides(&self) -> Hides<'_> {
        Hides {
            links: &self.hidden_links,
            cells: &self.hidden_edges,
            assertions: &self.hidden_assertions,
        }
    }

    pub(crate) fn hide_edits(&self) -> [u64; 3] {
        [
            self.hidden_links.edits(),
            self.hidden_edges.edits(),
            self.hidden_assertions.edits(),
        ]
    }
}

fn cell(from: NodeKey, to: NodeKey, statement: Option<&SemanticStatement>) -> EdgeCell {
    let term = statement.map_or_else(RelationTerm::traversal, |held| {
        RelationTerm::predicate(&held.predicate)
    });
    EdgeCell {
        from,
        to,
        selector: term.selector(),
    }
}

pub(crate) fn cells_between(
    graph: &Graph,
    from: NodeKey,
    to: NodeKey,
) -> impl Iterator<Item = EdgeCell> {
    graph
        .projected_relations_between(from, to)
        .flat_map(move |(_, relation)| {
            let stated = relation.payload().held_assertions().map(Some);
            stated
                .chain(relation.traversal_data().map(|_| None))
                .map(move |held| cell(from, to, held))
        })
}

pub(crate) fn visible_relations<'g, T>(
    graph: &'g Graph,
    hides: Hides<'_>,
    row: impl Fn(RelationKey, (NodeKey, NodeKey), Option<&'g SemanticStatement>) -> T,
) -> Vec<T> {
    let (mut stated, mut travelled) = (Vec::new(), Vec::new());
    for (key, from, to, relation) in graph.projected_links() {
        if hides.link(graph, key, from, to) {
            continue;
        }
        stated.extend(
            relation
                .payload()
                .held_assertions()
                .filter(|held| !hides.member(from, to, Some(held)))
                .map(|held| row(key, (from, to), Some(held))),
        );
        if relation.traversal_data().is_some() && !hides.member(from, to, None) {
            travelled.push(row(key, (from, to), None));
        }
    }
    stated.append(&mut travelled);
    stated
}

#[cfg(test)]
pub(crate) fn visible_relation_pairs(graph: &Graph, hides: Hides<'_>) -> Vec<(NodeKey, NodeKey)> {
    visible_relations(graph, hides, |_, ends, _| ends)
}

pub(crate) fn stratum_of(key: RelationKey) -> LinkStratum {
    match key {
        RelationKey::Surface(_) => LinkStratum::Surface,
        RelationKey::Resource(_) => LinkStratum::Resource,
    }
}

pub(crate) fn link_key(
    graph: &Graph,
    stratum: LinkStratum,
    from: NodeKey,
    to: NodeKey,
) -> Option<LinkKey> {
    let end = |page: NodeKey| match stratum {
        LinkStratum::Surface => Some(graph.get_node(page)?.id.to_string()),
        LinkStratum::Resource => {
            let resource = graph.resource(graph.shown_resource_id(page)?)?;
            Some(resource.canonical_iri().to_owned())
        },
    };
    Some(LinkKey::new(stratum, end(from)?, end(to)?))
}
