use kernel::graph::GraphInputKey;
use std::sync::mpsc::Receiver;

use crate::signals::{ClusterSet, CommunitySnapshot, community_louvain_on_snapshot};
use armillary::{ActorHandle, Emitter, Wake, spawn};

pub(crate) struct CommunityRequest {
    snapshot: CommunitySnapshot,
    revision: GraphInputKey,
}

pub(crate) struct CommunityUpdate {
    pub clusters: ClusterSet,
    pub revision: GraphInputKey,
}

pub(crate) struct CommunityActor {
    handle: ActorHandle<CommunityRequest>,
    updates: Receiver<CommunityUpdate>,
    inflight: Option<GraphInputKey>,
}

impl CommunityActor {
    pub fn spawn(wake: Wake) -> Self {
        let (handle, updates) = spawn(wake, |commands, out: Emitter<CommunityUpdate>| {
            while let Ok(CommunityRequest { snapshot, revision }) = commands.recv() {
                let clusters = community_louvain_on_snapshot(&snapshot);
                out.emit(CommunityUpdate { clusters, revision });
            }
        });
        Self {
            handle,
            updates,
            inflight: None,
        }
    }

    pub fn request(&mut self, snapshot: CommunitySnapshot, revision: GraphInputKey) {
        if self.inflight == Some(revision) {
            return;
        }
        if self.handle.command(CommunityRequest { snapshot, revision }) {
            self.inflight = Some(revision);
        }
    }

    pub fn drain(&mut self) -> Option<CommunityUpdate> {
        let mut latest = None;
        while let Ok(update) = self.updates.try_recv() {
            latest = Some(update);
        }
        if let Some(update) = &latest {
            if self.inflight == Some(update.revision) {
                self.inflight = None;
            }
        }
        latest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kernel::graph::fixtures::GraphFixtures;
    use std::sync::Arc;

    use kernel::geometry::PortablePoint;
    use kernel::graph::Graph;

    #[test]
    fn actor_round_trips_a_partition_with_its_revision() {
        let mut graph = Graph::new();
        let n: Vec<_> = (0..6)
            .map(|i| {
                graph.add_node(
                    format!("https://{i}.example"),
                    PortablePoint::new(i as f32, 0.0),
                )
            })
            .collect();
        for &(a, b) in &[(0, 1), (1, 2), (2, 0), (3, 4), (4, 5), (5, 3), (2, 3)] {
            graph.assert_semantic_predicate(n[a], n[b], "links".to_string());
        }

        let wake: Wake = Arc::new(|| {});
        let mut actor = CommunityActor::spawn(wake);
        let key = graph.structural_input_key();
        actor.request(CommunitySnapshot::from_graph(&graph), key);

        let mut update = None;
        for _ in 0..2_000_000 {
            if let Some(u) = actor.drain() {
                update = Some(u);
                break;
            }
            std::thread::yield_now();
        }
        let update = update.expect("the worker emitted a partition");
        assert_eq!(
            update.revision, key,
            "the result carries its request revision"
        );
        assert_eq!(
            update.clusters.clusters.len(),
            2,
            "two triangles => two communities"
        );
    }
}
