use std::collections::{HashMap, HashSet};

use crate::{
    AxisValue, FormFactor, IntelligenceSignals, LayoutStrategy, ProjectionDimension,
    ProjectionRequest, TargetSize, ViewIntent,
};
use kernel::geometry::PortablePoint;
use kernel::graph::RelationClaim;
use kernel::graph::{Graph, NodeKey};

use crate::signals::ChannelRegistry;

#[derive(Clone, Debug)]
pub struct CartographySceneOptions {
    pub form_factor: FormFactor,
    pub dimension: ProjectionDimension,
    pub focus: Option<NodeKey>,
    pub target_size: TargetSize,
    pub extents: Option<HashMap<NodeKey, (f32, f32)>>,
}

impl Default for CartographySceneOptions {
    fn default() -> Self {
        Self {
            form_factor: FormFactor::Canvas,
            dimension: ProjectionDimension::TwoD,
            focus: None,
            target_size: TargetSize::Default,
            extents: None,
        }
    }
}

impl CartographySceneOptions {
    pub fn canvas_pixels(width: u32, height: u32) -> Self {
        Self {
            target_size: TargetSize::Pixels { width, height },
            ..Self::default()
        }
    }

    pub fn minimap(width: f32, height: f32) -> Self {
        Self {
            form_factor: FormFactor::Minimap,
            target_size: TargetSize::Logical { width, height },
            ..Self::default()
        }
    }

    pub fn with_focus(mut self, focus: NodeKey) -> Self {
        self.focus = Some(focus);
        self
    }

    pub(crate) fn to_view_intent(&self) -> ViewIntent {
        let mut intent = ViewIntent::default();
        intent.form_factor = self.form_factor;
        intent.dimension = self.dimension;
        intent.focus = self.focus;
        intent.target_size = self.target_size;
        intent.extents = self.extents.clone();
        intent
    }
}

pub fn build_projection_request<'a>(
    graph: &'a Graph,
    signals: &'a IntelligenceSignals,
    options: &CartographySceneOptions,
) -> ProjectionRequest<'a> {
    ProjectionRequest {
        graph,
        signals,
        intent: options.to_view_intent(),
    }
}

pub fn project_with<S: LayoutStrategy>(
    graph: &Graph,
    signals: &IntelligenceSignals,
    options: &CartographySceneOptions,
    strategy: &S,
) -> crate::Projection {
    let request = build_projection_request(graph, signals, options);
    strategy.project(&request)
}

pub const CANVAS_LAYOUT_STRATEGIES: &[(&str, &str)] = &[
    ("phyllotaxis.default", "Spiral"),
    ("grid.default", "Grid"),
    ("spectral.default", "Spectral"),
    ("penrose.default", "Penrose"),
    ("lsystem.default", "Fractal"),
    ("kanban.default", "Columns (by site)"),
    ("kanban.community", "Columns (by cluster)"),
    ("timeline.default", "Timeline (by order)"),
    ("partition.default", "Partition (by site)"),
    ("sets.default", "Sets (by tag)"),
    ("provenance.default", "Provenance"),
    ("mosaic.default", "Mosaic (by site)"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct CanvasStrategyProjection {
    pub positions: Vec<(NodeKey, PortablePoint)>,
    pub score: Option<sceno::Score>,
    pub coverage: mere::model::coverage::CoverageNote,
    pub regions: Vec<crate::ProjectedRegion>,
}

fn spiral_in(
    registry: &mut ChannelRegistry,
    graph: &Graph,
    extents: Option<&HashMap<NodeKey, (f32, f32)>>,
    focus: Option<NodeKey>,
    recent_first: bool,
    zoom_level: f32,
    previous: Option<&sceno::Score>,
) -> crate::MereSpiralProjection {
    let order = if recent_first {
        crate::ORDER_RECENCY
    } else {
        crate::ORDER_TIMELINE
    };
    let signals = registry.disclose(graph, &[order, crate::WEIGHT_RECENCY], focus);
    crate::project_spiral_score_for_view(
        graph, &signals, order, extents, focus, zoom_level, previous,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn project_canvas_lens(
    registry: &mut ChannelRegistry,
    id: &str,
    graph: &Graph,
    focus: Option<NodeKey>,
    width: u32,
    height: u32,
    clusters: Option<&crate::ClusterSet>,
    bridges: Option<&crate::BridgeNodes>,
) -> crate::Projection {
    let mut projection = project_canvas_dispatch(
        registry, id, graph, focus, width, height, clusters, None, false,
    );
    projection.overlays = signal_overlays(clusters, bridges);
    projection
}

#[allow(clippy::too_many_arguments)]
pub fn project_canvas_strategy(
    registry: &mut ChannelRegistry,
    id: &str,
    graph: &Graph,
    focus: Option<NodeKey>,
    width: u32,
    height: u32,
    clusters: Option<&crate::ClusterSet>,
    extents: Option<&HashMap<NodeKey, (f32, f32)>>,
    recent_first: bool,
) -> Vec<(NodeKey, PortablePoint)> {
    project_canvas_dispatch(
        registry,
        id,
        graph,
        focus,
        width,
        height,
        clusters,
        extents,
        recent_first,
    )
    .nodes
    .iter()
    .map(|n| (n.node, n.position))
    .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn project_canvas_strategy_with_score(
    registry: &mut ChannelRegistry,
    id: &str,
    graph: &Graph,
    focus: Option<NodeKey>,
    width: u32,
    height: u32,
    clusters: Option<&crate::ClusterSet>,
    extents: Option<&HashMap<NodeKey, (f32, f32)>>,
    recent_first: bool,
) -> CanvasStrategyProjection {
    project_canvas_strategy_with_score_for_view(
        registry,
        id,
        graph,
        focus,
        width,
        height,
        clusters,
        extents,
        recent_first,
        1.0,
        None,
    )
}

impl crate::canvas::Canvas {
    pub fn registry_and_graph(&mut self) -> (&mut ChannelRegistry, &Graph) {
        (&mut self.channels, &self.graph)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn project_arrangement_for_view(
        &mut self,
        id: &str,
        width: u32,
        height: u32,
        extents: Option<&HashMap<NodeKey, (f32, f32)>>,
        recent_first: bool,
        zoom_level: f32,
        previous_score: Option<&sceno::Score>,
    ) -> CanvasStrategyProjection {
        if id == super::mosaic::MOSAIC_ARRANGEMENT {
            let projection = super::mosaic::project_mosaic(
                &mut self.channels,
                &self.graph,
                &self.mosaic,
                width,
                height,
                extents,
            );
            return CanvasStrategyProjection {
                positions: projection
                    .nodes
                    .iter()
                    .map(|n| (n.node, n.position))
                    .collect(),
                score: None,
                coverage: projection.metadata.coverage,
                regions: projection.regions,
            };
        }
        let focus = self.focused_key();
        project_strategy_in(
            &mut self.channels,
            id,
            &self.graph,
            focus,
            width,
            height,
            None,
            extents,
            recent_first,
            zoom_level,
            previous_score,
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub fn project_canvas_strategy_with_score_for_view(
    registry: &mut ChannelRegistry,
    id: &str,
    graph: &Graph,
    focus: Option<NodeKey>,
    width: u32,
    height: u32,
    clusters: Option<&crate::ClusterSet>,
    extents: Option<&HashMap<NodeKey, (f32, f32)>>,
    recent_first: bool,
    zoom_level: f32,
    previous_score: Option<&sceno::Score>,
) -> CanvasStrategyProjection {
    project_strategy_in(
        registry,
        id,
        graph,
        focus,
        width,
        height,
        clusters,
        extents,
        recent_first,
        zoom_level,
        previous_score,
    )
}

#[allow(clippy::too_many_arguments)]
fn project_strategy_in(
    registry: &mut ChannelRegistry,
    id: &str,
    graph: &Graph,
    focus: Option<NodeKey>,
    width: u32,
    height: u32,
    clusters: Option<&crate::ClusterSet>,
    extents: Option<&HashMap<NodeKey, (f32, f32)>>,
    recent_first: bool,
    zoom_level: f32,
    previous_score: Option<&sceno::Score>,
) -> CanvasStrategyProjection {
    if id == "phyllotaxis.default" {
        let result = spiral_in(
            registry,
            graph,
            extents,
            focus,
            recent_first,
            zoom_level,
            previous_score,
        );
        return CanvasStrategyProjection {
            positions: result
                .projection
                .nodes
                .iter()
                .map(|node| (node.node, node.position))
                .collect(),
            score: Some(result.score),
            coverage: result.projection.metadata.coverage,
            regions: Vec::new(),
        };
    }
    let projection = project_canvas_dispatch(
        registry,
        id,
        graph,
        focus,
        width,
        height,
        clusters,
        extents,
        recent_first,
    );
    CanvasStrategyProjection {
        positions: projection
            .nodes
            .iter()
            .map(|n| (n.node, n.position))
            .collect(),
        score: None,
        coverage: projection.metadata.coverage,
        regions: projection.regions,
    }
}

#[cfg(test)]
#[path = "cartography_scene/tests.rs"]
mod tests;

#[path = "cartography_scene/projection.rs"]
mod projection;

use projection::project_canvas_dispatch;

pub use projection::{project_canvas_subgraph, signal_overlays};
