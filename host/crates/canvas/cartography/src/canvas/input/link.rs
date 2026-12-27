use kernel::graph::apply::{self, GraphDelta};
use kernel::graph::{NavigationTrigger, NodeHistoryTransitionKind};

use super::Canvas;

impl Canvas {
    pub fn follow_link(
        &mut self,
        origin: uuid::Uuid,
        url: &str,
        new_surface: bool,
    ) -> Option<uuid::Uuid> {
        let origin = self.graph.get_node_key_by_id(origin)?;
        let existing = (!new_surface)
            .then(|| self.graph.get_node_by_url(url).map(|(key, _)| key))
            .flatten();
        let key = if let Some(key) = existing {
            apply::apply_graph_delta(
                &mut self.graph,
                GraphDelta::NavigateNodeWithTransition {
                    key,
                    url: url.to_string(),
                    transition: NodeHistoryTransitionKind::LinkClick,
                },
            );
            self.select_only(key);
            key
        } else {
            self.mint_node_as_with_transition(
                Some(origin),
                url,
                uuid::Uuid::new_v4(),
                NodeHistoryTransitionKind::LinkClick,
            )
        };
        apply::apply_graph_delta(
            &mut self.graph,
            GraphDelta::AppendTraversal {
                from: origin,
                to: key,
                trigger: NavigationTrigger::LinkClick,
                timestamp_ms: None,
            },
        );
        self.graph.get_node(key).map(|node| node.id)
    }
}
