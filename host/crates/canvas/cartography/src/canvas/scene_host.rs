// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! What every host does to open a graph on its saved scene and keep its
//! arrangement placed: find the container's scene, restore it, and drive the
//! arrangement each frame. Turnstone's main canvas and the mere view share it,
//! so a graph looks the same wherever it is drawn.

use kernel::graph::Graph;
use pandect::{NodeFacetStore, SavedSceneV3};
use uuid::Uuid;

use super::Canvas;
use super::saved_scene::{SceneReadError, read_scene};
pub use crate::saved_scene::scene_container;
use crate::saved_scene::stored_scene;

/// The saved scene on the container, read.
pub fn find_scene(
    facets: &NodeFacetStore,
    graph: &Graph,
    container: Option<Uuid>,
) -> Option<Result<SavedSceneV3, SceneReadError>> {
    let container = scene_container(facets, graph, container)?;
    stored_scene(facets, container).map(read_scene)
}

/// What opening a graph on its saved scene did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneOpened {
    /// A scene was applied.
    pub applied: bool,
    /// Its positions came from the scene, for the first frame to adopt.
    pub positions: bool,
    /// Whether the scene saved physics paused; `None` with no scene.
    pub paused: Option<bool>,
    /// Why a stored scene did not open; the graph opens on its defaults.
    pub refused: Option<String>,
}

impl Canvas {
    /// Dress the graph the canvas holds with the saved scene in `facets`, on
    /// `container` or the one container the store holds. A scene that does not
    /// read or apply leaves the canvas on its defaults and says why.
    pub fn open_saved_scene(
        &mut self,
        facets: &NodeFacetStore,
        container: Option<Uuid>,
        viewport: Option<(u32, u32)>,
    ) -> SceneOpened {
        let scene = match find_scene(facets, self.graph(), container) {
            None => return SceneOpened::default(),
            Some(Err(error)) => {
                return SceneOpened {
                    refused: Some(format!("{error:?}")),
                    ..SceneOpened::default()
                };
            },
            Some(Ok(scene)) => scene,
        };
        if let Err(error) = self.apply_scene(&scene, viewport) {
            return SceneOpened {
                refused: Some(error),
                ..SceneOpened::default()
            };
        }
        SceneOpened {
            applied: true,
            positions: !scene.cartography.is_empty(),
            paused: Some(scene.physics_paused),
            refused: None,
        }
    }

    /// The first frame after a restore adopts the saved, paused geometry as
    /// its layout: it records the viewport that received it rather than
    /// replacing it with a fresh projection. False when there is no
    /// arrangement or physics runs.
    pub fn prime_restored_layout(&mut self, width: u32, height: u32) -> bool {
        let Some(id) = self.layout_strategy().map(str::to_owned) else {
            return false;
        };
        if !self.physics_paused() {
            return false;
        }
        self.refresh_community_cache(&id);
        let focus = self.focused_key();
        self.note_strategy_computed(&id, width, height, focus);
        true
    }

    /// Place the graph by its arrangement for a `width` by `height` view when
    /// its inputs changed (the recompute gate): the host measures each node's
    /// footprint, the strategy places. True when it placed anything; a no-op
    /// with no arrangement.
    pub fn drive_layout_strategy(&mut self, width: u32, height: u32) -> bool {
        let Some(id) = self.layout_strategy().map(str::to_owned) else {
            return false;
        };
        self.refresh_community_cache(&id);
        let focus = self.focused_key();
        if !self.needs_strategy_recompute(&id, width, height, focus) {
            return false;
        }
        let extents = self.strategy_extents();
        let recent_first = self.size_by_recency();
        let previous = self.projection_score().cloned();
        let zoom = self.camera().zoom;
        let strategy = self.project_arrangement_for_view(
            &id,
            width,
            height,
            Some(&extents),
            recent_first,
            zoom,
            previous.as_ref(),
        );
        self.apply_strategy_positions(&strategy.positions);
        self.set_projection_score(strategy.score);
        self.set_strategy_regions(strategy.regions);
        self.note_strategy_computed(&id, width, height, focus);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saved_scene::write_saved_scene;
    use kernel::geometry::PortablePoint;
    use kernel::graph::apply::add_node;

    fn graph() -> (Graph, Uuid) {
        let mut graph = Graph::new();
        let id = Uuid::from_u128(1);
        add_node(&mut graph, Some(id), "https://one.test/".into(), PortablePoint::new(0., 0.));
        (graph, id)
    }

    fn scene(canvas: &Canvas, at: (f32, f32)) -> SavedSceneV3 {
        let mut scene = canvas
            .capture_scene("kept", "grid.default", "")
            .expect("a fresh canvas captures");
        scene.cartography = pandect::CartographyGeometry::from_positions([(Uuid::from_u128(1), at)]);
        scene.camera_zoom = 1.5;
        scene
    }

    #[test]
    fn the_one_container_outside_the_graph_is_found_without_being_named() {
        let (graph, _) = graph();
        let mut facets = NodeFacetStore::default();
        assert_eq!(scene_container(&facets, &graph, None), None);
        let canvas = Canvas::with_graph(graph.clone());
        let container = Uuid::from_u128(99);
        write_saved_scene(&mut facets, container, &scene(&canvas, (5., 6.)));
        assert_eq!(scene_container(&facets, &graph, None), Some(container));
        assert_eq!(scene_container(&facets, &graph, Some(container)), Some(container));
        assert_eq!(scene_container(&facets, &graph, Some(Uuid::from_u128(98))), None);
        // Two candidates: name none rather than guess.
        write_saved_scene(&mut facets, Uuid::from_u128(98), &scene(&canvas, (1., 1.)));
        assert_eq!(scene_container(&facets, &graph, None), None);
    }

    #[test]
    fn opening_applies_the_scene_and_a_missing_one_leaves_defaults() {
        let (graph, id) = graph();
        let mut canvas = Canvas::with_graph(graph.clone());
        let empty = NodeFacetStore::default();
        assert_eq!(canvas.open_saved_scene(&empty, None, None), SceneOpened::default());
        let mut facets = NodeFacetStore::default();
        write_saved_scene(&mut facets, Uuid::from_u128(99), &scene(&canvas, (5., 6.)));
        let opened = canvas.open_saved_scene(&facets, None, Some((400, 300)));
        assert!(opened.applied && opened.positions, "{opened:?}");
        assert_eq!(canvas.layout_strategy(), Some("grid.default"));
        assert_eq!(canvas.camera().zoom, 1.5);
        assert!(canvas.graph().get_node_key_by_id(id).is_some());
    }
}
