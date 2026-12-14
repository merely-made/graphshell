// A graph view of a session is a projection of the session's own graph.

use super::*;
use kernel::geometry::PortablePoint;
use kernel::graph::apply::{add_node, assert_relation};
use kernel::graph::{Graph, RelationClaim};

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// Three nodes, A linked to B, and a saved scene on container 99 that puts
/// A at the origin, B to its right and C below it.
fn session_graph() -> Graph {
    let mut graph = Graph::new();
    let mut keys = Vec::new();
    for n in 1..=3 {
        keys.push(add_node(
            &mut graph,
            Some(id(n)),
            format!("https://{n}.test/"),
            PortablePoint::new(0., 0.),
        ));
    }
    assert_relation(
        &mut graph,
        keys[0],
        keys[1],
        RelationClaim::of(mere::profile::core::ids::REL_HYPERLINK),
    );
    let canvas = cartography::canvas::Canvas::with_graph(graph.clone());
    let mut scene = canvas
        .capture_scene("kept", "grid.default", "")
        .expect("a fresh canvas captures");
    scene.cartography = pandect::CartographyGeometry::from_positions([(id(1), (0., 0.)), (id(2), (400., 0.)), (id(3), (0., 300.))]);
    let mut facets = graph.facets().clone();
    cartography::saved_scene::write_saved_scene(&mut facets, id(99), &scene);
    graph.install_facets(facets).expect("facets install");
    graph
}

#[test]
fn the_list_projection_keys_nodes_and_relations_as_the_route_does() {
    let source = GraphSource::new(session_graph(), 1, false);
    let model = source.graph_model();
    let keys: Vec<_> = model.nodes.iter().map(|n| n.key.clone()).collect();
    assert_eq!(keys, [1, 2, 3].map(|n| id(n).to_string()));
    assert_eq!(model.relations.len(), 1);
    let link = &model.relations[0];
    assert_eq!((link.from.as_str(), link.to.as_str()), (keys[0].as_str(), keys[1].as_str()));
    assert_eq!(link.provenance, Provenance::Other("link.resource".into()));
    assert_eq!(source.has_saved_scene(), cfg!(feature = "front-canvas"));
    assert!(!GraphSource::new(Graph::new(), 2, false).has_saved_scene());
}

#[test]
fn a_read_only_source_marks_the_region() {
    let source = GraphSource::new(session_graph(), 1, true);
    let host = Host::new(
        MereViewModel {
            title: "shared".into(),
            graph: source.graph_model(),
            source: Some(source),
            ..MereViewModel::default()
        },
        900,
        600,
    );
    let (dom, runner) = runner(host);
    assert_eq!(attr(&dom.borrow(), runner.root(), "data-read-only"), Some("true"));
}

#[cfg(feature = "front-canvas")]
#[test]
fn the_front_canvas_opens_the_sessions_graph_on_its_saved_scene() {
    let source = GraphSource::new(session_graph(), 1, true);
    let model = |layout: &str| MereViewModel {
        title: "shared".into(),
        graph: source.graph_model(),
        source: Some(source.clone()),
        layout: layout.into(),
        ..MereViewModel::default()
    };
    let positions = |host: &Host| -> Vec<(f32, f32)> {
        tier_view(host)
            .swatch()
            .projected_positions()
            .into_iter()
            .map(|(_, at)| at)
            .collect()
    };
    let saved = Host::new(model(SAVED_SCENE_LAYOUT), 800, 600);
    let at = positions(&saved);
    // The saved geometry, as it was saved: B right of A on A's row, C below A.
    assert!(at[1].0 > at[0].0 + 1.0, "{at:?}");
    assert!((at[1].1 - at[0].1).abs() < 1.0, "{at:?}");
    assert!(at[2].1 > at[0].1 + 1.0 && (at[2].0 - at[0].0).abs() < 1.0, "{at:?}");
    // Physics is off by default: a second reading is the same.
    assert_eq!(positions(&saved), at);
    // Another arrangement places the same graph its own way.
    let spiral = Host::new(model("phyllotaxis.default"), 800, 600);
    assert_ne!(positions(&spiral), at);
}
