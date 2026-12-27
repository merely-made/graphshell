use mere::ProjectionSource;
use mere::dataset::{IndexedDataset, Refresh};

use crate::graph::{Graph, GraphInputKey};

/// The index of a graph's statements, which follows the graph from edit to edit.
#[derive(Clone, Debug)]
pub struct HeldIndex {
    dataset: IndexedDataset,
    read: StatementsKey,
}

impl HeldIndex {
    pub fn new(graph: &Graph) -> Self {
        Self {
            dataset: IndexedDataset::for_graph(graph),
            read: graph.statements_key(),
        }
    }

    /// Reads what changed since the last time, or all of a graph that can't say.
    pub fn follow(&mut self, graph: &Graph) -> Refresh {
        let Some(touched) = graph.sources_since(self.read) else {
            *self = Self::new(graph);
            return Refresh::Rebuilt;
        };
        self.read = graph.statements_key();
        self.dataset.refresh(graph, &touched)
    }

    pub fn dataset(&self) -> &IndexedDataset {
        &self.dataset
    }
}

/// How far a reader of a graph's statements has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatementsKey([GraphInputKey; 3]);

impl Graph {
    pub fn statements_key(&self) -> StatementsKey {
        StatementsKey([
            self.structural_input_key(),
            self.content_input_key(),
            self.description_input_key(),
        ])
    }

    /// The pages to read again since `held`, or nothing if that means all of them.
    ///
    /// The resources say themselves which of them changed.
    pub fn sources_since(&self, held: StatementsKey) -> Option<Vec<ProjectionSource>> {
        let mut pages = Vec::new();
        for held in held.0 {
            let changes = self.changes_since(held)?;
            let there = changes.touched().into_iter();
            pages.extend(there.filter_map(|key| Some(self.get_node(key)?.id)));
            pages.extend(changes.gone);
        }
        pages.sort_unstable();
        pages.dedup();
        Some(pages.into_iter().map(ProjectionSource::Node).collect())
    }
}
