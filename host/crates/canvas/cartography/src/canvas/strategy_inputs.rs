use super::*;

#[derive(PartialEq, Eq)]
struct StrategyGraphInputs {
    nodes: Vec<(
        NodeKey,
        uuid::Uuid,
        Option<kernel::graph::SurfaceNodeLifetime>,
    )>,
    relations: Vec<(kernel::graph::RelationKey, kernel::graph::RelationView)>,
    payloads: Vec<(
        kernel::graph::RelationKey,
        mere::model::EdgePayload,
        Option<kernel::graph::TraversalData>,
    )>,
}

pub(super) struct StrategyGraphMemo {
    revision: kernel::graph::GraphInputKey,
    stamp: u64,
    inputs: StrategyGraphInputs,
}

impl Canvas {
    pub(super) fn strategy_graph_stamp(&self) -> u64 {
        let revision = self.graph.structural_input_key();
        let mut memo = self
            .strategy_graph_memo
            .lock()
            .expect("strategy input cache");
        if let Some(memo) = memo.as_ref()
            && memo.revision == revision
        {
            return memo.stamp;
        }
        let relations: Vec<_> = self.graph.projected_relations().collect();
        let mut seen = HashSet::new();
        let payloads = relations
            .iter()
            .filter_map(|(key, _)| {
                seen.insert(*key).then(|| {
                    let relation = self.graph.get_relation(*key).unwrap();
                    (
                        *key,
                        relation.payload().clone(),
                        relation.traversal_data().cloned(),
                    )
                })
            })
            .collect();
        let inputs = StrategyGraphInputs {
            nodes: self
                .graph
                .nodes()
                .map(|(key, node)| (key, node.id, self.graph.surface_node_lifetime(node.id)))
                .collect(),
            relations,
            payloads,
        };
        let stamp = match memo.as_ref() {
            Some(previous) if previous.inputs == inputs => previous.stamp,
            Some(previous) => previous.stamp.wrapping_add(1),
            None => 1,
        };
        *memo = Some(StrategyGraphMemo {
            revision,
            stamp,
            inputs,
        });
        stamp
    }
}
