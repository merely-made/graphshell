use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, PoisonError};

use incipit::forme::{SubgraphKind, SubgraphSpec};
use kernel::graph::Graph;
use kernel::rdf::HeldIndex;
use mere::dataset::Refresh;
use mere::query::sparql_resource_members_on;

use super::DerivedMembers;

/// The index of a graph, kept between the saved queries that read it.
#[derive(Default)]
pub(super) struct HeldDataset {
    index: Mutex<Option<HeldIndex>>,
    /// How often the whole graph was read.
    pub(super) builds: AtomicUsize,
}

impl Clone for HeldDataset {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl std::fmt::Debug for HeldDataset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("HeldDataset(..)")
    }
}

impl HeldDataset {
    pub(super) fn derive(
        &self,
        graph: &Graph,
        spec: &SubgraphSpec,
    ) -> Option<Result<DerivedMembers, String>> {
        let SubgraphKind::Sparql {
            query,
            member_variable,
        } = &spec.kind
        else {
            return None;
        };
        let mut held = self.index.lock().unwrap_or_else(PoisonError::into_inner);
        let (index, read) = match held.take() {
            Some(mut index) => {
                let read = index.follow(graph);
                (index, read)
            },
            None => (HeldIndex::new(graph), Refresh::Rebuilt),
        };
        self.builds
            .fetch_add(usize::from(read == Refresh::Rebuilt), Relaxed);
        let dataset = held.insert(index).dataset();
        Some(
            sparql_resource_members_on(dataset, graph, query, member_variable, Default::default())
                .map(|r| DerivedMembers {
                    members: r.members,
                    missing_resources: r.missing_resources,
                    coverage: r.coverage,
                })
                .map_err(String::from),
        )
    }
}
