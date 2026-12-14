// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

// The route's complete material is hydrated once and is the view's one source.

use kernel::geometry::PortablePoint;
use kernel::graph::Graph;
use kernel::graph::apply::add_node;
use scenotime::{Revision, SceneEpoch};

fn material(read_only: bool) -> crate::wire::SessionGraphV1 {
    let mut graph = Graph::new();
    for n in 1..=2u128 {
        add_node(
            &mut graph,
            Some(uuid::Uuid::from_u128(n)),
            format!("https://{n}.test/"),
            PortablePoint::new(0., 0.),
        );
    }
    crate::wire::SessionGraphV1 {
        schema: crate::wire::SESSION_GRAPH_SCHEMA.into(),
        application: "graphshell".into(),
        views: Default::default(),
        attention: Default::default(),
        session: pandect::SessionId(uuid::Uuid::from_u128(7)),
        read_only,
        epoch: SceneEpoch(1),
        revision: Revision(1),
        graph: graph.to_snapshot(),
        facets: graph.facets().clone(),
    }
}

#[test]
fn hydrated_material_is_the_models_source_and_its_list() {
    let mut panel = super::busy_tests::panel();
    panel.hydrate(&material(true)).unwrap();
    panel.fill_source();
    let source = panel.model().source.clone().expect("the material is the source");
    assert!(source.read_only);
    let keys: Vec<_> = panel.model().graph.nodes.iter().map(|n| n.key.clone()).collect();
    assert_eq!(keys, [1u128, 2].map(|n| uuid::Uuid::from_u128(n).to_string()));
    // A new reading is a new stamp, so the view remounts on it.
    panel.hydrate(&material(false)).unwrap();
    panel.fill_source();
    assert_ne!(panel.model().source.as_ref().unwrap().stamp, source.stamp);
    // Without a saved scene the arrangements are offered, spectral first.
    assert_eq!(panel.model().layout, "spectral.default");
    assert_eq!(panel.default_layout(), "spectral.default");
    panel.fail("closed".into());
    assert!(panel.source().is_none() && panel.model().source.is_none());
}
