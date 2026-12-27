use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use kernel::graph::{Graph, NodeKey, RelationTerm};
use kernel::workspace::ids as ws;
use mere::profile::core::ids;
use uuid::Uuid;

use super::{RouteEnd, RouteLimits};

type Path = Vec<NodeKey>;

const VISIT: u32 = 3;

/// What to say first: a stated relationship, then a hyperlink, then pages
/// arranged together, then a visit.
pub(super) fn standing(kind: &RelationTerm) -> u32 {
    if kind.is_traversal() {
        VISIT
    } else if kind.family() == ws::FAMILY_ARRANGEMENT {
        2
    } else {
        u32::from(kind.id() == Some(ids::REL_HYPERLINK))
    }
}

/// Fewest steps from each page to the goal. A page that is not listed is at
/// least `beyond` away.
struct Floors {
    known: HashMap<NodeKey, usize>,
    beyond: usize,
}

impl Floors {
    fn of(&self, key: NodeKey) -> usize {
        self.known.get(&key).copied().unwrap_or(self.beyond)
    }
}

struct Detour<'a> {
    start: NodeKey,
    goal: NodeKey,
    hops: usize,
    visits: bool,
    closed: &'a [NodeKey],
    not_first: &'a HashSet<NodeKey>,
}

struct Search<'a> {
    graph: &'a Graph,
    links: Vec<HashMap<NodeKey, u32>>,
    names: HashMap<NodeKey, (String, Uuid)>,
    budget: usize,
    spent: bool,
    too_far: bool,
}

pub(super) fn search(
    graph: &Graph,
    from: NodeKey,
    to: NodeKey,
    limits: RouteLimits,
    visits: bool,
) -> (Vec<Path>, RouteEnd) {
    let mut search = Search::new(graph, limits.visited);
    let mut paths = search.ranked(from, to, limits.hops, limits.routes, false);
    if visits && !search.spent && paths.len() < limits.routes {
        let wanted = limits.routes - paths.len();
        paths.extend(search.ranked(from, to, limits.hops, wanted, true));
    }
    let end = if search.spent {
        RouteEnd::SearchLimit
    } else if !paths.is_empty() {
        RouteEnd::Complete
    } else if search.too_far {
        RouteEnd::SearchLimit
    } else {
        RouteEnd::NotConnected
    };
    (paths, end)
}

impl<'a> Search<'a> {
    fn new(graph: &'a Graph, budget: usize) -> Self {
        let mut links: Vec<HashMap<NodeKey, u32>> = Vec::new();
        for (_, relation) in graph.projected_relations() {
            let (from, to) = (relation.from, relation.to);
            if from == to || graph.get_node(from).is_none() || graph.get_node(to).is_none() {
                continue;
            }
            let standing = standing(&relation.kind);
            for (a, b) in [(from, to), (to, from)] {
                if links.len() <= a.index() {
                    links.resize_with(a.index() + 1, HashMap::new);
                }
                let held = links[a.index()].entry(b).or_insert(standing);
                *held = (*held).min(standing);
            }
        }
        Self {
            graph,
            links,
            names: HashMap::new(),
            budget,
            spent: false,
            too_far: false,
        }
    }

    fn spend(&mut self) -> bool {
        self.spent |= self.budget == 0;
        self.budget = self.budget.saturating_sub(1);
        !self.spent
    }

    fn neighbours(&self, key: NodeKey, visits: bool) -> Vec<(NodeKey, u32)> {
        self.links
            .get(key.index())
            .into_iter()
            .flatten()
            .map(|(key, standing)| (*key, *standing))
            .filter(|(_, standing)| visits || *standing != VISIT)
            .collect()
    }

    fn name(&mut self, key: NodeKey) -> &(String, Uuid) {
        let graph = self.graph;
        self.names.entry(key).or_insert_with(|| {
            (
                graph.node_display_label(key),
                graph.get_node(key).map_or(Uuid::nil(), |node| node.id),
            )
        })
    }

    fn by_name(&mut self, a: NodeKey, b: NodeKey) -> Ordering {
        if a == b {
            return Ordering::Equal;
        }
        let a = self.name(a).clone();
        a.cmp(self.name(b))
    }

    fn weight(&self, path: &[NodeKey]) -> u32 {
        path.windows(2)
            .map(|pair| self.links[pair[0].index()][&pair[1]])
            .sum()
    }

    fn compare(&mut self, a: &Path, b: &Path) -> Ordering {
        let mut order = a
            .len()
            .cmp(&b.len())
            .then_with(|| self.weight(a).cmp(&self.weight(b)));
        for (a, b) in a.iter().zip(b) {
            if order.is_ne() {
                break;
            }
            order = self.by_name(*a, *b);
        }
        order
    }

    /// `None` when no route of at most `hops` steps exists.
    fn floors(
        &mut self,
        start: NodeKey,
        goal: NodeKey,
        hops: usize,
        visits: bool,
    ) -> Option<Floors> {
        let mut known = HashMap::from([(goal, 0)]);
        let mut edge = vec![goal];
        for depth in 1..=hops {
            let mut next = Vec::new();
            for key in std::mem::take(&mut edge) {
                if !self.spend() {
                    return None;
                }
                for (other, _) in self.neighbours(key, visits) {
                    known.entry(other).or_insert_with(|| {
                        next.push(other);
                        depth
                    });
                }
            }
            edge = next;
            if known.contains_key(&start) {
                return Some(Floors {
                    known,
                    beyond: depth + 1,
                });
            }
        }
        self.too_far |= !edge.is_empty();
        None
    }

    fn shortest(&mut self, detour: &Detour<'_>, floors: &Floors) -> Option<Path> {
        for length in floors.of(detour.start)..=detour.hops {
            let path = self.within(detour, floors, length);
            if path.is_some() || self.spent {
                return path;
            }
        }
        None
    }

    /// The best route of exactly `length` steps, layer by layer. Each layer
    /// is held in name order, so a page's best parent is its lightest one,
    /// then the earliest.
    fn within(&mut self, detour: &Detour<'_>, floors: &Floors, length: usize) -> Option<Path> {
        let mut parents: HashMap<NodeKey, NodeKey> = HashMap::new();
        let mut reached: HashSet<NodeKey> = detour.closed.iter().copied().collect();
        reached.insert(detour.start);
        let mut layer = vec![(detour.start, 0u32)];
        for depth in 1..=length {
            let mut next: HashMap<NodeKey, (u32, usize)> = HashMap::new();
            for (order, (key, weight)) in layer.iter().enumerate() {
                if !self.spend() {
                    return None;
                }
                for (other, standing) in self.neighbours(*key, detour.visits) {
                    if reached.contains(&other)
                        || depth + floors.of(other) > length
                        || (depth == 1 && detour.not_first.contains(&other))
                    {
                        continue;
                    }
                    let best = (weight + standing, order);
                    let held = next.entry(other).or_insert(best);
                    *held = (*held).min(best);
                }
            }
            for (key, (_, parent)) in &next {
                parents.insert(*key, layer[*parent].0);
                reached.insert(*key);
            }
            if next.contains_key(&detour.goal) {
                let mut path = vec![detour.goal];
                while let Some(parent) = parents.get(&path[path.len() - 1]) {
                    path.push(*parent);
                }
                path.reverse();
                return Some(path);
            }
            let mut row: Vec<_> = next.into_iter().collect();
            row.sort_by(|(a, (_, before)), (b, (_, after))| {
                before.cmp(after).then_with(|| self.by_name(*a, *b))
            });
            layer = row
                .into_iter()
                .map(|(key, (weight, _))| (key, weight))
                .collect();
        }
        None
    }

    /// Yen's algorithm. With `visits`, only routes that cannot do without one
    /// count towards `wanted`.
    fn ranked(
        &mut self,
        from: NodeKey,
        to: NodeKey,
        hops: usize,
        wanted: usize,
        visits: bool,
    ) -> Vec<Path> {
        let mut kept = Vec::new();
        let Some(floors) = self.floors(from, to, hops, visits).filter(|_| wanted > 0) else {
            return kept;
        };
        let mut taken: Vec<Path> = Vec::new();
        let mut offered: Vec<Path> = Vec::new();
        let first = Detour {
            start: from,
            goal: to,
            hops,
            visits,
            closed: &[],
            not_first: &HashSet::new(),
        };
        offered.extend(self.shortest(&first, &floors));
        while !offered.is_empty() {
            let mut best = 0;
            for index in 1..offered.len() {
                let (a, b) = (offered[index].clone(), offered[best].clone());
                if self.compare(&a, &b).is_lt() {
                    best = index;
                }
            }
            let path = offered.swap_remove(best);
            if !visits
                || path
                    .windows(2)
                    .any(|p| self.links[p[0].index()][&p[1]] == VISIT)
            {
                kept.push(path.clone());
                if kept.len() == wanted {
                    break;
                }
            }
            taken.push(path.clone());
            for turn in 0..path.len() - 1 {
                let root = &path[..=turn];
                let not_first: HashSet<NodeKey> = taken
                    .iter()
                    .filter(|other| other.starts_with(root))
                    .filter_map(|other| other.get(turn + 1).copied())
                    .collect();
                let detour = Detour {
                    start: path[turn],
                    goal: to,
                    hops: hops - turn,
                    visits,
                    closed: &path[..turn],
                    not_first: &not_first,
                };
                if let Some(rest) = self.shortest(&detour, &floors) {
                    let found = [&path[..turn], &rest[..]].concat();
                    if !offered.contains(&found) && !taken.contains(&found) {
                        offered.push(found);
                    }
                }
                if self.spent {
                    return kept;
                }
            }
        }
        kept
    }
}
