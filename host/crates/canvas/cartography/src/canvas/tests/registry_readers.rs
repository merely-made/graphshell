use crate::canvas::tests::ThroughView;
use kernel::graph::apply::{GraphDelta, apply_graph_delta};
use kernel::graph::fixtures::GraphFixtures;

use super::arrangement_goldens::topic_fixture;
use crate::canvas::channels::{Channel, OrderSource, WeightSource};
use crate::canvas::{Canvas, PhysicsChoice, PhysicsKindSource, PhysicsLaw, PhysicsOverlay};
use crate::signals::{ImportanceMetric, RegistryRuns};

const ARRANGEMENTS: [&str; 6] = [
    "kanban.default",
    "kanban.community",
    "timeline.default",
    "phyllotaxis.default",
    "spectral.default",
    "radial.default",
];

fn read_everything(canvas: &mut Canvas) {
    for _ in 0..3 {
        for id in ARRANGEMENTS {
            for recent_first in [true, false] {
                canvas.project_arrangement_for_view(id, 800, 600, None, recent_first, 1.0, None);
            }
        }
        for channel in [
            Channel::Order(OrderSource::Recency),
            Channel::Order(OrderSource::Timeline),
            Channel::Rings,
            Channel::Coords,
            Channel::Weight(WeightSource::Degree),
            Channel::Weight(WeightSource::Recency),
            Channel::Importance(ImportanceMetric::Betweenness),
            Channel::Bridges,
        ] {
            canvas.channel_values(channel);
        }
        for _ in 0..3 {
            canvas.frame(1024, 600);
        }
    }
}

#[test]
fn every_fact_runs_once_with_its_readers_live_and_once_more_when_its_key_moves() {
    let (graph, keys) = topic_fixture();
    let focus = graph.get_node(keys[0]).unwrap().id;
    let mut canvas = Canvas::with_graph(graph);
    assert_eq!(
        canvas.channel_runs(),
        RegistryRuns::default(),
        "nothing read yet"
    );
    assert!(canvas.select_member(focus), "a focus for Radial's rings");
    canvas
        .pick(&PhysicsChoice {
            law: PhysicsLaw::Kinds,
            overlays: vec![PhysicsOverlay::DomainCluster],
            kind: PhysicsKindSource::Site,
            groups: PhysicsKindSource::Cluster,
            ..Default::default()
        })
        .expect("not refused");
    canvas.set_size_by_importance(true);
    canvas.set_size_by_recency(true);
    canvas.set_gloss_size_by_importance(true);
    canvas.set_show_community_rings(true);
    canvas.set_show_bridge_rings(true);
    canvas.set_cluster_by_affinity(true);

    read_everything(&mut canvas);
    let once = RegistryRuns {
        community: 1,
        bridges: 1,
        affinity: 1,
        importance: 2,
        recency: 1,
        enumeration: 1,
        spectral: 1,
        rings: 1,
        degree_weights: 1,
        sites: 1,
    };
    assert_eq!(
        canvas.channel_runs(),
        once,
        "each fact once, however often read"
    );

    let visited = canvas.graph().get_node(keys[5]).unwrap().id;
    canvas.ingest_graph(|g| {
        apply_graph_delta(
            g,
            GraphDelta::ReplayTouchNodeLastVisitedById {
                node_id: visited,
                timestamp_ms: 1_800_000_000_000,
            },
        );
        true
    });
    read_everything(&mut canvas);
    assert_eq!(
        canvas.channel_runs(),
        RegistryRuns { recency: 2, ..once },
        "a visit reruns recency alone"
    );

    canvas.ingest_graph(|g| {
        g.assert_semantic_predicate(keys[0], keys[31], "links".to_string());
        true
    });
    read_everything(&mut canvas);
    assert_eq!(
        canvas.channel_runs(),
        RegistryRuns {
            community: 2,
            bridges: 2,
            affinity: 2,
            importance: 4,
            recency: 3,
            enumeration: 2,
            spectral: 2,
            rings: 2,
            degree_weights: 2,
            sites: 2,
        },
        "structure reruns each fact once"
    );
}
