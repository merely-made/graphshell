use super::*;
use crate::canvas::fold_projection::FoldProjection;
use kernel::geometry::PortablePoint;

pub(in crate::canvas) enum RouteEndpoint {
    Item(InstanceId),
    Summary(PortablePoint),
}

impl Canvas {
    pub(in crate::canvas) fn map_node(&self, id: InstanceId) -> Option<&kernel::graph::Node> {
        self.graph.get_node(self.map_scene.page(id)?)
    }

    pub fn route_members_off_map(&self) -> Vec<Uuid> {
        self.route
            .iter()
            .flat_map(|route| &route.members)
            .copied()
            .filter(|member| {
                !self
                    .graph
                    .get_node_key_by_id(*member)
                    .is_some_and(|key| self.scope_holds(key))
            })
            .collect()
    }

    pub(crate) fn route_keys(&self) -> Vec<NodeKey> {
        self.route
            .iter()
            .flat_map(|route| &route.members)
            .filter_map(|member| self.graph.get_node_key_by_id(*member))
            .collect()
    }

    pub(in crate::canvas) fn route_endpoint(
        &self,
        member: Uuid,
        folds: &[FoldProjection],
    ) -> Option<RouteEndpoint> {
        let key = self.graph.get_node_key_by_id(member)?;
        if !self.scope_holds(key) {
            return None;
        }
        let page = match folds.iter().find(|fold| fold.hides(key)) {
            None => key,
            Some(fold) => match fold.stand_in {
                Some(page) => page,
                None => {
                    return Some(RouteEndpoint::Summary(
                        fold.summary_center(|page| self.world_position_of(page))?,
                    ));
                },
            },
        };
        self.map_scene.focused(page).map(RouteEndpoint::Item)
    }
}
