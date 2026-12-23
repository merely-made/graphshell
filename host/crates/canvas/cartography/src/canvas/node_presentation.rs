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
}
#[cfg(test)]
#[path = "node_presentation_tests.rs"]
mod tests;
