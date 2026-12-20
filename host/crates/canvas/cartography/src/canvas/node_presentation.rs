use super::*;
impl Canvas {
    pub fn graph_view_epoch(&self) -> u64 {
        self.graph_view_epoch
    }
    pub fn node_presentation_screen_size(&self, member: uuid::Uuid) -> Option<f64> {
        let key = self.graph.get_node_key_by_id(member)?;
        let billboard = self.node_billboard(key)?;
        let size = f64::from(billboard.local_side * billboard.zoom);
        (size.is_finite() && size >= 0.).then_some(size)
    }
    pub(crate) fn node_effective_local_corner_radius(&self, key: NodeKey, side: f32) -> f32 {
        let half = side * 0.5;
        let shape = self.node_shape(key);
        let mark_body = matches!(
            self.requested_node_mark(key).map(|mark| mark.body),
            Some(scenograph::presentation::Body::Silhouette(_)),
        );
        if shape.outline().is_some() {
            return 0.0;
        }
        if self.graph_grammar && !mark_body {
            let attention = self
                .graph
                .get_node(key)
                .and_then(|node| self.member_attention(node.id));
            return match attention {
                Some(scenograph::attention::Attention::Forward)
                | Some(scenograph::attention::Attention::Suggestion) => half,
                _ => 2.0_f32.min(half),
            };
        }
        if !mark_body && self.node_representation_class(key).contains("glyph") {
            return half;
        }
        match shape {
            NodeShape::Square => 0.0,
            NodeShape::RoundedSquare => 9.0_f32.min(half),
            NodeShape::Circle => half,
            NodeShape::Diamond | NodeShape::Hexagon => 0.0,
        }
    }
    pub fn set_node_rule_representations(
        &mut self,
        epoch: u64,
        rungs: HashMap<uuid::Uuid, sceno::Representation>,
    ) -> Result<bool, String> {
        self.set_node_rule_presentation(epoch, rungs, HashMap::new())
    }
    pub fn node_rule_representation(&self, member: uuid::Uuid) -> Option<&sceno::Representation> {
        self.node_rule_representations
            .get(&member)
            .or_else(|| self.node_rule_marks.get(&member).map(|mark| &mark.detail))
    }
    pub(crate) fn node_representation_class(&self, key: NodeKey) -> &'static str {
        let requested = self
            .graph
            .get_node(key)
            .and_then(|node| self.node_rule_representations.get(&node.id))
            .or_else(|| {
                self.member_of(key)
                    .and_then(|id| self.node_rule_marks.get(&id))
                    .map(|mark| &mark.detail)
            })
            .or_else(|| self.projection_representation(key));
        match requested {
            Some(sceno::Representation::Glyph) => " gnode-representation-glyph",
            Some(sceno::Representation::LivePane) => " gnode-representation-live-pane",
            _ => " gnode-representation-card",
        }
    }
}
#[cfg(test)]
#[path = "node_presentation_tests.rs"]
mod tests;
