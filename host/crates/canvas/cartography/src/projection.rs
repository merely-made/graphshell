use kernel::geometry::{PortablePoint, PortableRect};
use kernel::graph::{EdgeKey, Graph, NodeKey};
use mere::model::coverage::{CoverageLayer, CoverageLimit, CoverageNote};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

use crate::minimap::MinimapDescriptor;
use crate::overlay::Overlay;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Projection {
    pub nodes: Vec<PositionedNode>,
    pub edges: Vec<PositionedEdge>,
    pub overlays: Vec<Overlay>,
    pub minimap: Option<MinimapDescriptor>,
    pub content_bounds: PortableRect,
    pub metadata: ProjectionMetadata,
    #[serde(default)]
    pub regions: Vec<ProjectedRegion>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectedRegion {
    pub contour: Vec<PortablePoint>,
    pub label: Option<String>,
    pub members: Vec<NodeKey>,
}

impl Projection {
    pub fn empty() -> Self {
        Self::default()
    }

    pub fn with_graph_coverage(mut self, graph: &Graph) -> Self {
        let mut coverage = graph.coverage_note();
        let nodes: HashSet<_> = self.nodes.iter().map(|node| node.node).collect();
        let resources: HashSet<_> = nodes
            .iter()
            .filter_map(|&node| graph.shown_resource_id(node))
            .collect();
        coverage.add_count(
            CoverageLayer::Projection,
            "Surfaces omitted from projection",
            graph
                .nodes()
                .filter(|(key, _)| !nodes.contains(key))
                .count(),
        );
        coverage.add_count(
            CoverageLayer::Projection,
            "held Resources without a projected appearance",
            graph
                .resource_nodes()
                .filter(|resource| !resources.contains(&resource.id()))
                .count(),
        );
        let pair = |a, b| if a <= b { (a, b) } else { (b, a) };
        let represented: HashSet<_> = self
            .edges
            .iter()
            .filter(|edge| nodes.contains(&edge.from) && nodes.contains(&edge.to))
            .map(|edge| pair(edge.from, edge.to))
            .collect();
        let held: HashSet<_> = graph
            .projected_relations()
            .map(|(_, relation)| pair(relation.from, relation.to))
            .collect();
        coverage.add_count(
            CoverageLayer::Projection,
            "relation pairs omitted from projection",
            held.difference(&represented).count(),
        );
        if !self.metadata.faults.is_empty() {
            coverage.add_count(
                CoverageLayer::Projection,
                "required projection channels unavailable",
                self.metadata.faults.len(),
            );
        }
        for limit in &self.metadata.coverage.limits {
            if limit.layer == CoverageLayer::Projection
                && matches!(
                    limit.reason.as_str(),
                    "projection focus unavailable" | "projection strategy unavailable"
                )
            {
                coverage.push(limit.clone());
            }
        }
        self.metadata.coverage = coverage;
        self
    }

    pub fn unavailable(graph: &Graph, reason: &str) -> Self {
        let mut projection = Self::empty();
        projection
            .metadata
            .coverage
            .push(CoverageLimit::new(CoverageLayer::Projection, reason));
        projection.with_graph_coverage(graph)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ProjectionMetadata {
    pub strategy_id: Option<String>,
    pub settled: bool,
    #[serde(default)]
    pub faults: Vec<crate::signals::SignalFault>,
    #[serde(default)]
    pub coverage: CoverageNote,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PositionedNode {
    pub node: NodeKey,
    pub position: PortablePoint,
    pub radius: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PositionedEdge {
    pub edge: Option<EdgeKey>,
    pub from: NodeKey,
    pub to: NodeKey,
    pub path: Vec<PortablePoint>,
    pub weight: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projection_empty_has_no_geometry() {
        let p = Projection::empty();
        assert!(p.nodes.is_empty());
        assert!(p.edges.is_empty());
        assert!(p.overlays.is_empty());
        assert!(p.minimap.is_none());
    }
}

#[cfg(test)]
mod coverage_tests {
    use super::*;
    use kernel::graph::Graph;
    use mere::model::SemanticStatementSpec;
    use mere::model::coverage::{CoverageLayer, CoverageLimit, CoverageNote};

    #[test]
    fn output_omissions_and_scene_lowering_preserve_coverage() {
        let mut graph = Graph::new();
        let a = kernel::graph::apply::add_node(
            &mut graph,
            None,
            "https://example.org/a".into(),
            Default::default(),
        );
        let b = kernel::graph::apply::add_node(
            &mut graph,
            None,
            "https://example.org/b".into(),
            Default::default(),
        );
        graph
            .try_assert_semantic_statement(
                a,
                a,
                SemanticStatementSpec {
                    predicate: mere::profile::core::iri(mere::profile::core::ids::REL_CITES).into(),
                    ..Default::default()
                },
            )
            .unwrap();
        let known = CoverageNote {
            limits: CoverageLayer::ALL
                .into_iter()
                .map(|layer| CoverageLimit::new(layer, "host boundary"))
                .collect(),
        };
        graph.set_known_coverage(known.clone());
        let mut projection = Projection {
            nodes: vec![PositionedNode {
                node: a,
                position: Default::default(),
                radius: 0.0,
            }],
            ..Projection::empty()
        }
        .with_graph_coverage(&graph);
        assert!(
            known
                .limits
                .iter()
                .all(|limit| projection.metadata.coverage.limits.contains(limit))
        );
        for reason in [
            "Surfaces omitted from projection",
            "held Resources without a projected appearance",
            "relation pairs omitted from projection",
        ] {
            assert!(
                projection
                    .metadata
                    .coverage
                    .limits
                    .iter()
                    .any(|limit| limit.reason == reason && limit.count == Some(1)),
                "{reason}"
            );
        }
        let scene = crate::scene_from_projection(
            &projection,
            |key| graph.get_node(key).unwrap().id.to_string(),
            |_| None,
        );
        assert_eq!(scene.coverage, projection.metadata.coverage);
        assert_eq!(scene.scene.items.len(), 1);
        let geometry = projection.nodes.clone();
        graph.set_known_coverage(Default::default());
        projection = projection.with_graph_coverage(&graph);
        assert_eq!(projection.nodes, geometry);
        assert!(
            !projection
                .metadata
                .coverage
                .limits
                .iter()
                .any(|limit| limit.reason == "host boundary")
        );
        projection.nodes.push(PositionedNode {
            node: b,
            position: Default::default(),
            radius: 0.0,
        });
        projection.edges.push(PositionedEdge {
            edge: None,
            from: a,
            to: a,
            path: vec![],
            weight: 1.0,
        });
        assert!(
            projection
                .with_graph_coverage(&graph)
                .metadata
                .coverage
                .limits
                .is_empty()
        );
    }
    #[test]
    fn missing_channels_on_an_empty_graph_are_a_projection_limit() {
        use crate::{IntelligenceSignals, LayoutStrategy, ProjectionRequest, ViewIntent};
        let graph = Graph::new();
        let signals = IntelligenceSignals::default();
        let request = ProjectionRequest {
            graph: &graph,
            signals: &signals,
            intent: ViewIntent::default(),
        };
        let projection = crate::adapters::GridAdapter::default().project(&request);
        assert!(!projection.metadata.faults.is_empty());
        assert!(
            projection
                .metadata
                .coverage
                .limits
                .iter()
                .any(|limit| limit.layer == CoverageLayer::Projection
                    && limit.reason == "required projection channels unavailable")
        );
        let spiral =
            crate::project_spiral_score(&graph, &signals, crate::ORDER_TIMELINE, None, None);
        assert!(
            spiral
                .projection
                .metadata
                .coverage
                .limits
                .iter()
                .any(|limit| limit.reason == "required projection channels unavailable")
        );
    }
}
