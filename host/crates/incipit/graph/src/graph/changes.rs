use std::collections::VecDeque;

use uuid::Uuid;

use super::{Graph, GraphInputKey, NodeKey, RelationKey};

const KEPT: usize = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    Page(NodeKey),
    Pair(NodeKey, NodeKey),
    Elsewhere,
}

#[derive(Clone, Copy, Debug)]
struct Step {
    before: u64,
    change: Change,
}

#[derive(Clone, Debug, Default)]
pub(super) struct ChangeLog {
    steps: VecDeque<Step>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphChanges {
    pub pages: Vec<NodeKey>,
    pub pairs: Vec<(NodeKey, NodeKey)>,
}

impl GraphChanges {
    pub fn is_empty(&self) -> bool {
        self.pages.is_empty() && self.pairs.is_empty()
    }

    pub fn touched(&self) -> Vec<NodeKey> {
        let mut pages = self.pages.clone();
        pages.extend(self.pairs.iter().flat_map(|&(a, b)| [a, b]));
        pages.sort_unstable();
        pages.dedup();
        pages
    }
}

impl ChangeLog {
    pub(super) fn forget(&mut self) {
        self.steps.clear();
    }

    pub(super) fn record(&mut self, before: u64, changes: impl IntoIterator<Item = Change>) {
        let held = self.steps.len();
        self.steps.extend(
            changes
                .into_iter()
                .take(KEPT + 1)
                .map(|change| Step { before, change }),
        );
        if self.steps.len() == held {
            self.steps.push_back(Step {
                before,
                change: Change::Elsewhere,
            });
        }
        if let Some(spare) = self.steps.len().checked_sub(KEPT + 1) {
            let cut = self.steps[spare].before;
            let keep = self.steps.partition_point(|step| step.before <= cut);
            self.steps.drain(..keep);
        }
    }

    fn since(&self, held: u64) -> Option<GraphChanges> {
        let first = self.steps.partition_point(|step| step.before < held);
        if self.steps.get(first)?.before != held {
            return None;
        }
        let mut found = GraphChanges::default();
        for step in self.steps.range(first..) {
            match step.change {
                Change::Page(page) => found.pages.push(page),
                Change::Pair(a, b) => found.pairs.push(if a <= b { (a, b) } else { (b, a) }),
                Change::Elsewhere => {},
            }
        }
        found.pages.sort_unstable();
        found.pages.dedup();
        found.pairs.sort_unstable();
        found.pairs.dedup();
        Some(found)
    }
}

impl Graph {
    pub fn changes_since(&self, held: GraphInputKey) -> Option<GraphChanges> {
        let input = self
            .runtime_input_keys
            .iter()
            .position(|key| key.same_source(held))?;
        if self.runtime_input_keys[input] == held {
            return Some(GraphChanges::default());
        }
        self.change_logs[input].since(held.parts().1)
    }

    pub(super) fn links_changed(&mut self, pairs: impl IntoIterator<Item = (NodeKey, NodeKey)>) {
        self.structure_changed(pairs.into_iter().map(|(a, b)| Change::Pair(a, b)));
    }

    pub(super) fn relation_changed(&mut self, key: RelationKey) {
        self.relations_changed(&[key]);
    }

    pub(super) fn relations_changed(&mut self, keys: &[RelationKey]) {
        let mut pairs = Vec::new();
        for key in keys {
            match *key {
                RelationKey::Surface(key) => {
                    pairs.extend(self.inner.inner().edge_endpoints(key));
                },
                RelationKey::Resource(key) => {
                    let ends = self.resources.inner().edge_endpoints(key.raw());
                    if let Some((from, to)) = ends.and_then(|(from, to)| {
                        Some((
                            self.resources.node(from)?.id(),
                            self.resources.node(to)?.id(),
                        ))
                    }) {
                        pairs.extend(self.pairs_showing(from, to).take(KEPT + 1));
                    }
                },
            }
        }
        self.links_changed(pairs);
    }

    pub(super) fn pairs_showing(
        &self,
        from: Uuid,
        to: Uuid,
    ) -> impl Iterator<Item = (NodeKey, NodeKey)> + use<> {
        let (sources, targets) = (self.pages_showing(from), self.pages_showing(to));
        let across = targets.len();
        (0..sources.len() * across).map(move |at| (sources[at / across], targets[at % across]))
    }

    pub(super) fn pages_showing(&self, resource: Uuid) -> Vec<NodeKey> {
        self.surface_ids_showing_resource(resource)
            .into_iter()
            .filter_map(|id| self.get_node_key_by_id(id))
            .collect()
    }

    pub(super) fn pairs_of(&self, page: NodeKey) -> Vec<(NodeKey, NodeKey)> {
        self.projected_neighbors(page)
            .take(KEPT + 1)
            .map(|neighbor| (page, neighbor))
            .collect()
    }
}

#[cfg(test)]
#[path = "tests/changes.rs"]
mod tests;
