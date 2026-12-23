//! How two pages connect: the shortest routes between them over the same
//! relations that Related and Inspect list.

use kernel::graph::{Graph, GraphInputKey, NodeKey, RelationTerm};
use uuid::Uuid;

use super::{RelationshipTarget, relationship_label};

mod search;
mod words;

pub use words::{NOT_CONNECTED, RoutePart, route_names, route_sentence, route_text};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouteLimits {
    pub routes: usize,
    pub hops: usize,
    /// Pages looked at across the whole query.
    pub visited: usize,
}

impl Default for RouteLimits {
    fn default() -> Self {
        Self {
            routes: 3,
            hops: 6,
            visited: 20_000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RouteQuery<G> {
    pub graph: G,
    pub from: Uuid,
    pub to: Uuid,
    pub limits: RouteLimits,
    pub visits: bool,
}

impl<G> RouteQuery<G> {
    pub fn new(graph: G, from: Uuid, to: Uuid) -> Self {
        Self {
            graph,
            from,
            to,
            limits: RouteLimits::default(),
            visits: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepRelation {
    pub kind: RelationTerm,
    /// The step runs from the link's target to its source.
    pub against: bool,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteStep {
    pub from: Uuid,
    pub to: Uuid,
    /// Every relation joining the two pages, the one to say first in front.
    pub relations: Vec<StepRelation>,
}

impl RouteStep {
    pub fn target<G>(&self, graph: G, relation: usize) -> Option<RelationshipTarget<G>> {
        let relation = self.relations.get(relation)?;
        Some(RelationshipTarget {
            graph,
            source: self.from,
            member: self.to,
            kind: relation.kind.clone(),
            incoming: relation.against,
        })
    }

    pub fn is_visit(&self) -> bool {
        self.relations.iter().all(|r| r.kind.is_traversal())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub steps: Vec<RouteStep>,
}

impl Route {
    pub fn members(&self) -> impl Iterator<Item = Uuid> + '_ {
        self.steps
            .first()
            .map(|step| step.from)
            .into_iter()
            .chain(self.steps.iter().map(|step| step.to))
    }

    pub fn needs_visit(&self) -> bool {
        self.steps.iter().any(RouteStep::is_visit)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteEnd {
    Complete,
    NotConnected,
    /// The search stopped at a limit, so more may be there to find.
    SearchLimit,
    MissingPage(Uuid),
    SamePage,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Routes<G> {
    pub query: RouteQuery<G>,
    pub revision: GraphInputKey,
    pub routes: Vec<Route>,
    pub end: RouteEnd,
}

impl<G> Routes<G> {
    pub fn is_current(&self, graph: &Graph) -> bool {
        self.revision == graph.structural_input_key()
    }
}

pub fn find_routes<G: Copy>(graph: &Graph, query: &RouteQuery<G>) -> Routes<G> {
    let answer = |routes, end| Routes {
        query: *query,
        revision: graph.structural_input_key(),
        routes,
        end,
    };
    let key = |id: Uuid| graph.get_node_by_id(id).map(|(key, _)| key);
    let Some(from) = key(query.from) else {
        return answer(Vec::new(), RouteEnd::MissingPage(query.from));
    };
    let Some(to) = key(query.to) else {
        return answer(Vec::new(), RouteEnd::MissingPage(query.to));
    };
    if from == to {
        return answer(Vec::new(), RouteEnd::SamePage);
    }
    let (paths, end) = search::search(graph, from, to, query.limits, query.visits);
    let routes = paths
        .iter()
        .map(|path| route(graph, path, query.visits))
        .collect();
    answer(routes, end)
}

fn route(graph: &Graph, path: &[NodeKey], visits: bool) -> Route {
    let id = |key| graph.get_node(key).map_or(Uuid::nil(), |node| node.id);
    let mut steps: Vec<RouteStep> = path
        .windows(2)
        .map(|pair| RouteStep {
            from: id(pair[0]),
            to: id(pair[1]),
            relations: Vec::new(),
        })
        .collect();
    let mut seen = std::collections::HashSet::new();
    for (_, relation) in graph.projected_relations() {
        if relation.kind.is_traversal() && !visits {
            continue;
        }
        for (index, pair) in path.windows(2).enumerate() {
            let against = (relation.to, relation.from) == (pair[0], pair[1]);
            if !against && (relation.from, relation.to) != (pair[0], pair[1]) {
                continue;
            }
            if seen.insert((index, against, relation.kind.selector())) {
                steps[index].relations.push(StepRelation {
                    label: relationship_label(&relation.kind, against),
                    kind: relation.kind.clone(),
                    against,
                });
            }
        }
    }
    for step in &mut steps {
        step.relations.sort_by(|a, b| {
            search::standing(&a.kind)
                .cmp(&search::standing(&b.kind))
                .then(a.against.cmp(&b.against))
                .then(a.label.cmp(&b.label))
        });
    }
    Route { steps }
}

#[cfg(test)]
mod tests;
