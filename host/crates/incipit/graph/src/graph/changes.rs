use uuid::Uuid;

use super::{Graph, GraphInputKey, NodeKey, RelationKey};

pub(super) type ChangeLog = mere::model::ChangeLog<Change>;

const KEPT: usize = ChangeLog::KEPT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    Page(NodeKey),
    Pair(NodeKey, NodeKey),
    /// A page that was removed. Its key may stand for another page by now.
    Gone(Uuid),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GraphChanges {
    pub pages: Vec<NodeKey>,
    pub pairs: Vec<(NodeKey, NodeKey)>,
    pub gone: Vec<Uuid>,
}

impl GraphChanges {
    pub fn is_empty(&self) -> bool {
        self.pages.is_empty() && self.pairs.is_empty() && self.gone.is_empty()
    }

    pub fn touched(&self) -> Vec<NodeKey> {
        let mut pages = self.pages.clone();
        pages.extend(self.pairs.iter().flat_map(|&(a, b)| [a, b]));
        pages.sort_unstable();
        pages.dedup();
        pages
    }

    fn of<'a>(changes: impl Iterator<Item = &'a Change>) -> Self {
        let mut found = Self::default();
        for change in changes {
            match *change {
                Change::Page(page) => found.pages.push(page),
                Change::Pair(a, b) => found.pairs.push(if a <= b { (a, b) } else { (b, a) }),
                Change::Gone(page) => found.gone.push(page),
            }
        }
        found.pages.sort_unstable();
        found.pages.dedup();
        found.pairs.sort_unstable();
        found.pairs.dedup();
        found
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
        let changes = self.change_logs[input].since(held.parts().1)?;
        Some(GraphChanges::of(changes))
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
