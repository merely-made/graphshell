use std::sync::{Mutex, PoisonError};

use incipit::forme::{SubgraphKind, SubgraphSpec};
use kernel::graph::Graph;
use mere::query::{IndexedDataset, sparql_resource_members_on};

use super::DerivedMembers;

#[derive(Default)]
pub(super) struct HeldDataset {
    dataset: Mutex<Option<IndexedDataset>>,
    #[cfg(test)]
    pub(super) builds: std::sync::atomic::AtomicUsize,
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
        let mut held = self.dataset.lock().unwrap_or_else(PoisonError::into_inner);
        if !held.as_ref().is_some_and(|d| d.is_current(graph)) {
            #[cfg(test)]
            self.builds
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            *held = Some(IndexedDataset::for_graph(graph));
        }
        let dataset = held.as_ref()?;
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
