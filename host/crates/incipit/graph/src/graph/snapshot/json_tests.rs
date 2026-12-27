use std::cell::Cell;

use euclid::default::Point2D;

use super::tests::resource_snapshot_fixture;
use crate::graph::apply::{GraphDelta, apply_graph_delta};
use crate::graph::{Graph, NavigationTrigger};
use crate::persistence::GraphSnapshot;

fn in_steps(graph: &Graph) -> (Vec<u8>, usize) {
    let rests = Cell::new(0);
    let bytes = pollster::block_on(
        graph.snapshot_json_at(7, &async || rests.set(rests.get() + 1)),
    )
    .unwrap();
    (bytes, rests.get())
}

#[test]
fn a_snapshot_written_in_steps_is_the_json_of_the_whole_snapshot() {
    let (snapshot, ..) = resource_snapshot_fixture();
    let mut graph = Graph::from_snapshot(&snapshot);
    let whole = |graph: &Graph| serde_json::to_vec(&graph.to_snapshot_at(7)).unwrap();
    assert_eq!(in_steps(&graph).0, whole(&graph));
    assert_eq!(in_steps(&Graph::new()).0, whole(&Graph::new()));

    let pages: Vec<_> = (0..600)
        .map(|page| {
            let at = Point2D::new(page as f32, 0.0);
            graph.add_node(format!("https://site-{}.test/{page}", page % 7), at)
        })
        .collect();
    for (from, to) in (0..600).map(|page| (page, page * 31 % 600)) {
        apply_graph_delta(
            &mut graph,
            GraphDelta::AppendTraversal {
                from: pages[from],
                to: pages[to],
                trigger: NavigationTrigger::Programmatic,
                timestamp_ms: Some(from as u64),
            },
        );
    }
    let (bytes, rests) = in_steps(&graph);
    assert_eq!(bytes, whole(&graph));
    assert!(rests > 3, "{rests} rests in {} bytes", bytes.len());

    let GraphSnapshot {
        nodes,
        edges,
        import_records: _,
        timestamp_secs,
        fields: _,
        couplings: _,
        navigation: _,
        resources,
        resource_edges,
        shown_resources,
        assertion_schema,
    } = serde_json::from_slice(&bytes).unwrap();
    assert_eq!((nodes.len(), timestamp_secs, assertion_schema), (601, 7, 1));
    assert!(edges.len() > 500);
    assert!(!resources.is_empty() && !resource_edges.is_empty() && !shown_resources.is_empty());
}
