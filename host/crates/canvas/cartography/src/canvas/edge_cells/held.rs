use std::collections::HashSet;
use std::num::NonZeroUsize;
use std::ops::Deref;
use std::sync::Arc;

use kernel::graph::{Graph, GraphInputKey, NodeKey, RelationKey, RelationRef};
use mere::model::{GraphScope, SemanticStatement};
use mere::profile::core::ids::{REL_CONTRADICTS, REL_SUPPORTS};
use scenograph::link::{LinkMarks, LinkStratum};
use seiche::{EdgeRun, EdgeTopology};

use super::endpoint_pair;
use crate::canvas::LinkAppearance;
use crate::canvas::hides::{Hides, link_key, stratum_of};

const MANY_PAIRS: usize = 256;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HeldLink {
    pub from: NodeKey,
    pub to: NodeKey,
    pub appearance: Arc<LinkAppearance>,
    pub paired: bool,
    pub forward: usize,
    pub reverse: usize,
}

impl HeldLink {
    fn ends(&self) -> (NodeKey, NodeKey) {
        (self.from, self.to)
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct HeldLinks {
    pub revision: u64,
    rows: Vec<HeldLink>,
}

impl HeldLinks {
    pub(crate) fn read(graph: &Graph, hides: Hides<'_>) -> Self {
        Self {
            revision: 0,
            rows: all_links(graph, hides),
        }
    }

    pub(crate) fn topology(&self) -> EdgeTopology {
        let run = |from, to, count| {
            NonZeroUsize::new(count).map(|count| EdgeRun::new((from, to), count))
        };
        EdgeTopology::from_runs(
            self.iter()
                .flat_map(|link| {
                    [
                        run(link.from, link.to, link.forward),
                        run(link.to, link.from, link.reverse),
                    ]
                })
                .flatten(),
        )
    }

    pub(crate) fn pairs(&self) -> impl Iterator<Item = (NodeKey, NodeKey)> {
        self.chunk_by(|a, b| a.ends() == b.ends())
            .map(|links| links[0].ends())
    }

    pub(crate) fn joins(&self, a: NodeKey, b: NodeKey) -> bool {
        self.binary_search_by_key(&endpoint_pair(a, b), HeldLink::ends)
            .is_ok()
    }
}

impl Deref for HeldLinks {
    type Target = [HeldLink];

    fn deref(&self) -> &[HeldLink] {
        &self.rows
    }
}

#[derive(Default)]
pub(crate) struct LinkMemo {
    read_from: Option<(GraphInputKey, [u64; 3])>,
    links: Arc<HeldLinks>,
}

impl LinkMemo {
    pub(crate) fn get(
        &mut self,
        graph: &Graph,
        hides: Hides<'_>,
        hide_edits: [u64; 3],
    ) -> Arc<HeldLinks> {
        let structure = graph.structural_input_key();
        let changes = self
            .read_from
            .filter(|(_, hidden)| *hidden == hide_edits)
            .and_then(|(held, _)| graph.changes_since(held));
        self.read_from = Some((structure, hide_edits));
        if changes.as_ref().is_some_and(|changes| changes.pairs.is_empty()) {
            return Arc::clone(&self.links);
        }
        let links = Arc::make_mut(&mut self.links);
        links.revision += 1;
        match changes.filter(|changes| changes.pairs.len() <= MANY_PAIRS) {
            Some(changes) => refresh(&mut links.rows, graph, hides, &changes.pairs),
            None => links.rows = all_links(graph, hides),
        }
        Arc::clone(&self.links)
    }
}

fn refresh(
    rows: &mut Vec<HeldLink>,
    graph: &Graph,
    hides: Hides<'_>,
    pairs: &[(NodeKey, NodeKey)],
) {
    rows.retain(|row| pairs.binary_search(&row.ends()).is_err());
    for &(a, b) in pairs {
        let mut pair = PairLinks::default();
        for (key, relation) in graph.projected_relations_between(a, b) {
            pair.add(key, relation, (a, b), false, hides);
        }
        if a != b {
            for (key, relation) in graph.projected_relations_between(b, a) {
                pair.add(key, relation, (b, a), true, hides);
            }
        }
        pair.finish(graph, (a, b), hides, rows);
    }
    rows.sort_by_key(HeldLink::ends);
}

fn all_links(graph: &Graph, hides: Hides<'_>) -> Vec<HeldLink> {
    let mut relations: Vec<_> = graph
        .projected_links()
        .map(|(key, from, to, relation)| (endpoint_pair(from, to), from > to, key, relation))
        .collect();
    relations.sort_by_key(|(pair, ..)| *pair);
    let mut rows = Vec::with_capacity(relations.len());
    for relations in relations.chunk_by(|a, b| a.0 == b.0) {
        let (a, b) = relations[0].0;
        let mut pair = PairLinks::default();
        for &(_, reverse, key, relation) in relations {
            let ends = if reverse { (b, a) } else { (a, b) };
            pair.add(key, relation, ends, reverse, hides);
        }
        pair.finish(graph, (a, b), hides, &mut rows);
    }
    rows
}

#[derive(Default)]
struct PairLinks<'a> {
    resource: LinkRest<'a>,
    surface: LinkRest<'a>,
}

impl<'a> PairLinks<'a> {
    fn add(
        &mut self,
        key: RelationKey,
        relation: RelationRef<'a>,
        (from, to): (NodeKey, NodeKey),
        reverse: bool,
        hides: Hides<'_>,
    ) {
        let rest = match stratum_of(key) {
            LinkStratum::Resource => &mut self.resource,
            LinkStratum::Surface => &mut self.surface,
        };
        for statement in relation.payload().held_assertions() {
            if !hides.member(from, to, Some(statement)) {
                rest.assertion(statement);
                rest.point(reverse);
            }
        }
        if relation.traversal_data().is_some() && !hides.member(from, to, None) {
            rest.travels += 1;
            rest.point(reverse);
        }
    }

    fn finish(
        self,
        graph: &Graph,
        (from, to): (NodeKey, NodeKey),
        hides: Hides<'_>,
        rows: &mut Vec<HeldLink>,
    ) {
        let first = rows.len();
        for (stratum, rest) in [
            (LinkStratum::Resource, self.resource),
            (LinkStratum::Surface, self.surface),
        ] {
            let (forward, reverse) = (rest.forward, rest.reverse);
            let Some((marks, strength)) = rest.summary() else {
                continue;
            };
            let Some(key) = link_key(graph, stratum, from, to) else {
                continue;
            };
            if hides.links.contains(&key) {
                continue;
            }
            rows.push(HeldLink {
                from,
                to,
                paired: false,
                forward,
                reverse,
                appearance: Arc::new(LinkAppearance {
                    key,
                    display_from: from,
                    display_to: to,
                    marks,
                    strength,
                }),
            });
        }
        if let [resource, surface] = &mut rows[first..] {
            resource.paired = true;
            surface.paired = true;
        }
    }
}

#[derive(Default)]
struct LinkRest<'a> {
    first: Option<(&'a str, &'a GraphScope)>,
    others: HashSet<(&'a str, &'a GraphScope)>,
    travels: usize,
    forward: usize,
    reverse: usize,
    supports: bool,
    contradicts: bool,
}

impl<'a> LinkRest<'a> {
    fn point(&mut self, reverse: bool) {
        self.forward += usize::from(!reverse);
        self.reverse += usize::from(reverse);
    }

    fn assertion(&mut self, statement: &'a SemanticStatement) {
        let held = (statement.statement_id.as_str(), &statement.graph_scope);
        match self.first {
            None => self.first = Some(held),
            Some(first) if first == held => {},
            Some(_) => {
                self.others.insert(held);
            },
        }
        let says = |term| mere::profile::core::iri(term) == statement.predicate;
        self.supports |= says(REL_SUPPORTS);
        self.contradicts |= says(REL_CONTRADICTS);
    }

    fn summary(self) -> Option<(LinkMarks, f32)> {
        let count = usize::from(self.first.is_some()) + self.others.len() + self.travels;
        (count > 0).then_some((
            LinkMarks {
                forward: self.forward > 0,
                reverse: self.reverse > 0,
                opposed: self.supports && self.contradicts,
            },
            count as f32,
        ))
    }
}
