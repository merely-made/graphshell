use super::*;
use mere_view::{GraphSource, SAVED_SCENE_LAYOUT};

const LAYOUTS: [(&str, &str); 3] = [
    ("spectral.default", "Spectral"),
    ("grid.default", "Grid"),
    ("phyllotaxis.default", "Spiral"),
];

impl MereRouteSession {
    pub(super) fn hydrate(&mut self, material: &crate::wire::SessionGraphV1) -> Result<(), String> {
        let graph = material.clone().into_graph()?;
        self.stamp += 1;
        let read_only = material.read_only || self.reader;
        self.source = Some(GraphSource::new(graph, self.stamp, read_only));
        Ok(())
    }

    #[must_use]
    pub fn reader(mut self) -> Self {
        self.reader = true;
        self.read_only = true;
        self
    }

    pub fn read_only(&self) -> bool {
        self.read_only
    }

    pub fn source(&self) -> Option<&GraphSource> {
        self.source.as_ref()
    }

    pub fn default_layout(&self) -> &'static str {
        if self.source.as_ref().is_some_and(GraphSource::has_saved_scene) {
            SAVED_SCENE_LAYOUT
        } else {
            LAYOUTS[0].0
        }
    }

    pub(super) fn fill_source(&mut self) {
        if let Some(source) = &self.source {
            self.model.graph = source.graph_model();
        }
        self.model.source = self.source.clone();
        let scene = self.default_layout() == SAVED_SCENE_LAYOUT;
        self.model.layouts = scene
            .then_some((SAVED_SCENE_LAYOUT, "Saved scene"))
            .into_iter()
            .chain(LAYOUTS)
            .map(|(id, label)| (id.into(), label.into()))
            .collect();
        self.model.layout = self.default_layout().into();
    }
}
