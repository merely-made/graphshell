use std::collections::HashMap;

use kernel::geometry::PortablePoint;
use kernel::graph::RelationClaim;
use kernel::graph::fixtures::GraphFixtures;
use kernel::graph::{Graph, NodeKey};
use uuid::Uuid;

use super::*;
use crate::projection::Projection;
use crate::request::{AxisValue, TargetSize, ViewIntent};
use crate::signals::{
    COORDS_HOST, COORDS_SPECTRAL, IntelligenceSignals, NodeEmbeddings, NodeOrder, NodeRings,
    ORDER_TIMELINE, RINGS_FOCUS, Signal, SignalFault,
};

const EPSILON: f32 = 0.01;

fn fixture() -> (Graph, Vec<NodeKey>) {
    fixture_in_store(false)
}

fn fixture_in_store(legacy_surface: bool) -> (Graph, Vec<NodeKey>) {
    let mut graph = Graph::new();
    let keys: Vec<NodeKey> = (0..7u8)
        .map(|i| {
            let id = Uuid::from_u128(0x1000_0000_0000_0000_0000_0000_0000_0000u128 + i as u128);
            graph.add_node_with_id(
                id,
                format!("https://parity.example/{i}"),
                PortablePoint::new(0.0, 0.0),
            )
        })
        .collect();
    let hyperlink = || RelationClaim::of(mere::profile::core::ids::REL_HYPERLINK);
    let mut assert = |from, to| {
        if legacy_surface {
            let from_id = graph.get_node(from).unwrap().id.to_string();
            let to_id = graph.get_node(to).unwrap().id.to_string();
            kernel::graph::replay_captured_deltas_onto(
                &mut graph,
                [kernel::graph::CapturedDelta::ReplayAssertRelationByIds {
                    from_id,
                    to_id,
                    relation: hyperlink(),
                }],
            );
        } else {
            graph.assert_relation(from, to, hyperlink());
        }
    };
    for spoke in 1..=3 {
        assert(keys[0], keys[spoke]);
    }
    assert(keys[4], keys[5]);
    assert_eq!(graph.edge_count(), if legacy_surface { 4 } else { 0 });
    assert_eq!(
        graph.resource_relations().count(),
        if legacy_surface { 0 } else { 4 }
    );
    (graph, keys)
}

fn ordered(graph: &Graph) -> IntelligenceSignals {
    IntelligenceSignals::new().with(
        ORDER_TIMELINE,
        Signal::Order(NodeOrder {
            order: graph.nodes().map(|(key, _)| key).collect(),
        }),
    )
}

fn coords(keys: &[NodeKey]) -> Signal {
    Signal::Coords(NodeEmbeddings {
        coords: keys
            .iter()
            .enumerate()
            .map(|(i, key)| (*key, (i as f32 / 6.0 - 0.5, 0.25)))
            .collect(),
    })
}

fn intent(axis: Option<HashMap<NodeKey, AxisValue>>, focus: Option<NodeKey>) -> ViewIntent {
    ViewIntent {
        target_size: TargetSize::default(),
        axis_values: axis,
        focus,
        ..ViewIntent::default()
    }
}

fn assert_golden(label: &str, keys: &[NodeKey], projection: &Projection, golden: &[(f32, f32)]) {
    let by_key: HashMap<NodeKey, PortablePoint> = projection
        .nodes
        .iter()
        .map(|node| (node.node, node.position))
        .collect();
    assert_eq!(
        by_key.len(),
        golden.len(),
        "{label}: placed {} nodes, golden has {}",
        by_key.len(),
        golden.len()
    );
    for (index, key) in keys.iter().enumerate() {
        let placed = by_key
            .get(key)
            .unwrap_or_else(|| panic!("{label}: node {index} was not placed"));
        let (x, y) = golden[index];
        assert!(
            (placed.x - x).abs() < EPSILON && (placed.y - y).abs() < EPSILON,
            "{label}: node {index} moved — golden ({x:.4}, {y:.4}), now ({:.4}, {:.4})",
            placed.x,
            placed.y
        );
    }
}

fn timeline_axis(keys: &[NodeKey]) -> HashMap<NodeKey, AxisValue> {
    keys.iter()
        .enumerate()
        .map(|(i, key)| (*key, AxisValue::Numeric(i as f64)))
        .collect()
}

fn kanban_axis(keys: &[NodeKey]) -> HashMap<NodeKey, AxisValue> {
    keys.iter()
        .enumerate()
        .map(|(i, key)| {
            let tag = match i % 3 {
                0 => "alpha",
                1 => "beta",
                _ => "gamma",
            };
            (*key, AxisValue::Categorical(tag.to_string()))
        })
        .collect()
}

#[test]
fn grid_matches_the_pre_migration_placement() {
    let (graph, keys) = fixture();
    let signals = ordered(&graph);
    let projection = GridAdapter::default().project(&ProjectionRequest {
        graph: &graph,
        signals: &signals,
        intent: intent(None, None),
    });
    assert_golden(
        "grid",
        &keys,
        &projection,
        &[
            (0.0, 0.0),
            (120.0, 0.0),
            (240.0, 0.0),
            (0.0, 120.0),
            (120.0, 120.0),
            (240.0, 120.0),
            (0.0, 240.0),
        ],
    );
}

#[test]
fn phyllotaxis_matches_the_pre_migration_placement() {
    let (graph, keys) = fixture();
    let signals = ordered(&graph);
    let projection = PhyllotaxisAdapter::default().project(&ProjectionRequest {
        graph: &graph,
        signals: &signals,
        intent: intent(None, None),
    });
    assert_golden(
        "phyllotaxis",
        &keys,
        &projection,
        &[
            (0.0, 0.0),
            (-16.2221, 14.8608),
            (2.7201, -30.9936),
            (23.1846, 30.2403),
            (-43.3274, -7.6640),
            (41.5073, -26.4035),
            (-13.9898, 52.0412),
        ],
    );
}

#[test]
fn penrose_matches_the_pre_migration_placement() {
    let (graph, keys) = fixture();
    let signals = ordered(&graph);
    let projection = PenroseAdapter::default().project(&ProjectionRequest {
        graph: &graph,
        signals: &signals,
        intent: intent(None, None),
    });
    assert_golden(
        "penrose",
        &keys,
        &projection,
        &[
            (0.0, 0.0),
            (400.0, 0.0),
            (323.6068, 235.1141),
            (123.6068, 380.4226),
            (-123.6068, 380.4226),
            (-323.6068, 235.1141),
            (-400.0, 0.0),
        ],
    );
}

#[test]
fn lsystem_matches_the_pre_migration_placement() {
    let (graph, keys) = fixture();
    let signals = ordered(&graph);
    let projection = LSystemAdapter::default().project(&ProjectionRequest {
        graph: &graph,
        signals: &signals,
        intent: intent(None, None),
    });
    assert_golden(
        "lsystem",
        &keys,
        &projection,
        &[
            (-200.0, -200.0),
            (-66.6666, -200.0),
            (-66.6666, -66.6667),
            (-200.0, -66.6667),
            (-200.0, 66.6667),
            (-200.0, 200.0),
            (-66.6666, 200.0),
        ],
    );
}

#[test]
fn spectral_places_the_coordinates_it_is_handed_and_rings_out_without_them() {
    let (graph, keys) = fixture();
    let signals = ordered(&graph).with(COORDS_SPECTRAL, coords(&keys));
    let projection = SpectralAdapter::default().project(&ProjectionRequest {
        graph: &graph,
        signals: &signals,
        intent: intent(None, None),
    });
    let first = projection
        .nodes
        .iter()
        .find(|node| node.node == keys[0])
        .expect("placed")
        .position;
    assert!((first.x + 160.0).abs() < EPSILON, "{first:?}");
    assert!((first.y - 80.0).abs() < EPSILON, "{first:?}");

    let empty = ordered(&graph).with(COORDS_SPECTRAL, Signal::Coords(NodeEmbeddings::default()));
    let fallback = SpectralAdapter::default().project(&ProjectionRequest {
        graph: &graph,
        signals: &empty,
        intent: intent(None, None),
    });
    assert_eq!(fallback.nodes.len(), keys.len());
    assert!(fallback.metadata.faults.is_empty());
}

#[test]
fn an_adapter_reports_a_missing_or_mistyped_channel_and_places_nothing() {
    let (graph, keys) = fixture();
    let project = |signals: &IntelligenceSignals| {
        SpectralAdapter::default().project(&ProjectionRequest {
            graph: &graph,
            signals,
            intent: intent(None, None),
        })
    };
    let no_order = project(&IntelligenceSignals::new().with(COORDS_SPECTRAL, coords(&keys)));
    assert!(no_order.nodes.is_empty());
    assert_eq!(
        no_order.metadata.faults,
        vec![SignalFault::Missing {
            id: ORDER_TIMELINE.into()
        }]
    );
    assert_eq!(
        no_order.metadata.strategy_id.as_deref(),
        Some(SpectralAdapter::PROJECTION_ID)
    );
    let no_coords = project(&ordered(&graph));
    assert!(no_coords.nodes.is_empty());
    assert_eq!(
        no_coords.metadata.faults,
        vec![SignalFault::Missing {
            id: COORDS_SPECTRAL.into()
        }]
    );
    let mistyped = project(&ordered(&graph).with(
        COORDS_SPECTRAL,
        Signal::Rings(NodeRings {
            rings: vec![(keys[0], 0)],
        }),
    ));
    assert!(mistyped.nodes.is_empty());
    assert_eq!(
        mistyped.metadata.faults,
        vec![SignalFault::Mistyped {
            id: COORDS_SPECTRAL.into(),
            expected: crate::signals::SignalKind::Coords,
            found: crate::signals::SignalKind::Rings,
        }]
    );
    let whole = project(&ordered(&graph).with(COORDS_SPECTRAL, coords(&keys)));
    assert_eq!(whole.nodes.len(), keys.len());
    assert!(whole.metadata.faults.is_empty());
}

#[test]
fn the_score_takes_its_ordinals_from_the_request_order() {
    let (graph, keys) = fixture();
    let place = |signals: &IntelligenceSignals| -> HashMap<NodeKey, PortablePoint> {
        GridAdapter::default()
            .project(&ProjectionRequest {
                graph: &graph,
                signals,
                intent: intent(None, None),
            })
            .nodes
            .iter()
            .map(|node| (node.node, node.position))
            .collect()
    };
    let forward = place(&ordered(&graph));
    let mut reversed: Vec<NodeKey> = keys.clone();
    reversed.reverse();
    let backward = place(
        &IntelligenceSignals::new()
            .with(ORDER_TIMELINE, Signal::Order(NodeOrder { order: reversed })),
    );
    assert_eq!(backward[&keys[6]], forward[&keys[0]]);
    assert_eq!(backward[&keys[0]], forward[&keys[6]]);
}

#[test]
fn timeline_matches_the_pre_migration_placement() {
    let (graph, keys) = fixture();
    let signals = ordered(&graph);
    let projection = TimelineAdapter::default().project(&ProjectionRequest {
        graph: &graph,
        signals: &signals,
        intent: intent(Some(timeline_axis(&keys)), None),
    });
    assert_golden(
        "timeline",
        &keys,
        &projection,
        &[
            (0.0, 0.0),
            (133.3333, 0.0),
            (266.6667, 0.0),
            (400.0, 0.0),
            (533.3334, 0.0),
            (666.6666, 0.0),
            (800.0, 0.0),
        ],
    );
}

#[test]
fn kanban_matches_the_pre_migration_placement() {
    let (graph, keys) = fixture();
    let signals = ordered(&graph);
    let projection = KanbanAdapter::default().project(&ProjectionRequest {
        graph: &graph,
        signals: &signals,
        intent: intent(Some(kanban_axis(&keys)), None),
    });
    assert_golden(
        "kanban",
        &keys,
        &projection,
        &[
            (0.0, 0.0),
            (240.0, 0.0),
            (480.0, 0.0),
            (0.0, 80.0),
            (240.0, 80.0),
            (480.0, 80.0),
            (0.0, 160.0),
        ],
    );
}

#[test]
fn radial_matches_the_pre_migration_placement_from_the_rings_it_is_handed() {
    let (graph, keys) = fixture();
    let rings = NodeRings {
        rings: [(0, 0), (1, 1), (2, 1), (3, 1)]
            .into_iter()
            .map(|(i, ring)| (keys[i], ring))
            .collect(),
    };
    let signals = ordered(&graph).with(RINGS_FOCUS, Signal::Rings(rings));
    let projection = RadialAdapter::default().project(&ProjectionRequest {
        graph: &graph,
        signals: &signals,
        intent: intent(None, Some(keys[0])),
    });
    assert_golden(
        "radial",
        &keys,
        &projection,
        &[
            (0.0, 0.0),
            (120.0, 0.0),
            (-60.0, 103.9230),
            (-60.0, -103.9230),
            (240.0, 0.0),
            (-120.0, 207.8461),
            (-120.0, -207.8461),
        ],
    );
}

#[test]
fn radial_without_a_focus_places_nothing() {
    let (graph, _) = fixture();
    let signals = ordered(&graph);
    let projection = RadialAdapter::default().project(&ProjectionRequest {
        graph: &graph,
        signals: &signals,
        intent: intent(None, None),
    });
    assert!(projection.nodes.is_empty());
    assert_eq!(
        projection.metadata.strategy_id.as_deref(),
        Some(RadialAdapter::PROJECTION_ID),
        "an empty projection still names the strategy that produced it"
    );
}

#[test]
fn divergence_penrose_runs_centre_out_from_the_tiling_not_the_configured_centre() {
    let (graph, keys) = fixture();
    let signals = ordered(&graph);
    let centre = sceno::Vec2::new(1000.0, -500.0);
    let projection = PenroseAdapter {
        config: sceno::Penrose {
            center: centre,
            ..sceno::Penrose::default()
        },
    }
    .project(&ProjectionRequest {
        graph: &graph,
        signals: &signals,
        intent: intent(None, None),
    });

    let by_key: HashMap<NodeKey, PortablePoint> = projection
        .nodes
        .iter()
        .map(|node| (node.node, node.position))
        .collect();
    let reach = |key: &NodeKey| {
        let at = by_key[key];
        ((at.x - centre.x).powi(2) + (at.y - centre.y).powi(2)).sqrt()
    };
    assert!(
        reach(&keys[0]) < reach(&keys[6]),
        "the first ordinal must be the one nearest the configured centre"
    );
    assert!(reach(&keys[0]) < 1.0, "and it is the tiling's own centre");
}

#[test]
fn divergence_timeline_zero_span_places_rather_than_producing_nan() {
    let (graph, keys) = fixture();
    let signals = ordered(&graph);
    let axis: HashMap<NodeKey, AxisValue> = keys
        .iter()
        .map(|key| (*key, AxisValue::Numeric(7.0)))
        .collect();
    let projection = TimelineAdapter::default().project(&ProjectionRequest {
        graph: &graph,
        signals: &signals,
        intent: intent(Some(axis), None),
    });
    assert_eq!(projection.nodes.len(), 7);
    for node in &projection.nodes {
        assert!(
            node.position.x.is_finite() && node.position.y.is_finite(),
            "{:?} is not a position",
            node.position
        );
    }
}

#[test]
fn divergence_leave_in_place_resolves_to_the_disclosed_coordinate() {
    let (graph, keys) = fixture();
    let signals = ordered(&graph);
    let origin = sceno::Vec2::new(50.0, -25.0);
    let projection = TimelineAdapter {
        config: sceno::Timeline {
            origin,
            fallback: sceno::TimelineFallback::LeaveInPlace,
            ..sceno::Timeline::default()
        },
    }
    .project(&ProjectionRequest {
        graph: &graph,
        signals: &signals,
        intent: intent(
            Some(HashMap::from([(keys[0], AxisValue::Numeric(0.0))])),
            None,
        ),
    });

    let by_key: HashMap<NodeKey, PortablePoint> = projection
        .nodes
        .iter()
        .map(|node| (node.node, node.position))
        .collect();
    for key in &keys[1..] {
        let at = by_key[key];
        assert!(
            (at.x - origin.x).abs() < EPSILON && (at.y - origin.y).abs() < EPSILON,
            "an undisclosed item falls back to the arrangement origin, not nowhere: {at:?}"
        );
    }
}

#[test]
fn the_embedded_merge_places_both_producers_identically() {
    let (graph, keys) = fixture();
    let signals = ordered(&graph).with(COORDS_HOST, coords(&keys));
    let projection = SemanticEmbeddingAdapter::default().project(&ProjectionRequest {
        graph: &graph,
        signals: &signals,
        intent: intent(None, None),
    });
    assert_eq!(projection.nodes.len(), 7);
    let by_key: HashMap<NodeKey, PortablePoint> = projection
        .nodes
        .iter()
        .map(|node| (node.node, node.position))
        .collect();
    let first = by_key[&keys[0]];
    assert!((first.x + 200.0).abs() < EPSILON, "{first:?}");
    assert!((first.y - 100.0).abs() < EPSILON, "{first:?}");
}

#[test]
fn the_graph_only_table_dispatches_each_strategy_it_lists_and_no_other() {
    let (graph, keys) = fixture();
    let signals = ordered(&graph).with(COORDS_SPECTRAL, Signal::Coords(NodeEmbeddings::default()));
    let request = ProjectionRequest {
        graph: &graph,
        signals: &signals,
        intent: intent(None, None),
    };
    for id in GRAPH_ONLY_STRATEGIES {
        let projection = project_graph_only(id, &request).expect(id);
        assert_eq!(projection.metadata.strategy_id.as_deref(), Some(*id));
        assert_eq!(projection.nodes.len(), keys.len(), "{id} places every node");
    }
    let placed = |projection: &Projection| -> HashMap<NodeKey, PortablePoint> {
        projection
            .nodes
            .iter()
            .map(|node| (node.node, node.position))
            .collect()
    };
    let direct = GridAdapter::default().project(&request);
    let tabled = project_graph_only(GridAdapter::PROJECTION_ID, &request).expect("grid");
    assert_eq!(placed(&tabled), placed(&direct));
    for other in [
        "radial.default",
        "kanban.default",
        "timeline.default",
        "nope",
    ] {
        assert!(project_graph_only(other, &request).is_none(), "{other}");
    }
}
