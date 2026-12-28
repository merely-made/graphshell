use super::*;
use kernel::geometry::PortablePoint;
use kernel::graph::apply::{add_node, assert_relation};
use kernel::graph::{Graph, RelationClaim};

#[cfg(feature = "front-canvas")]
#[path = "source/faces.rs"]
mod faces;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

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
    scene.cartography = pandect::CartographyGeometry::from_positions([
        (id(1), (0., 0.)),
        (id(2), (400., 0.)),
        (id(3), (0., 300.)),
    ]);
    scene.camera_offset = (47., 51.);
    scene.camera_zoom = 1.25;
    scene.cartography = scene.cartography.with_sizes([(id(2), 64.)]);
    scene.selected = vec![id(2)];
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
    assert_eq!(
        (link.from.as_str(), link.to.as_str()),
        (keys[0].as_str(), keys[1].as_str())
    );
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
    assert_eq!(
        attr(&dom.borrow(), runner.root(), "data-read-only"),
        Some("true")
    );
}

#[cfg(feature = "front-canvas")]
#[test]
fn the_front_opens_the_sessions_graph_on_its_saved_scene() {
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
    assert!(at[1].0 > at[0].0 + 1.0, "{at:?}");
    assert!((at[1].1 - at[0].1).abs() < 1.0, "{at:?}");
    assert!(
        at[2].1 > at[0].1 + 1.0 && (at[2].0 - at[0].0).abs() < 1.0,
        "{at:?}"
    );
    assert_eq!(positions(&saved), at);
    let swatch = tier_view(&saved).swatch();
    let selected = id(2).to_string();
    assert_eq!(swatch.selected.as_ref(), Some(&selected));
    let body = swatch
        .projected_node_footprint(&selected)
        .expect("saved size");
    assert!((body.width - 80.).abs() < 0.01);
    assert!((body.left + body.width * 0.5 - at[1].0).abs() < 0.01);
    assert!((at[0].0 - 47.).abs() < 0.01 && (at[0].1 - 51.).abs() < 0.01);
    assert!((at[1].0 - 547.).abs() < 0.01);
    let spiral = Host::new(model("phyllotaxis.default"), 800, 600);
    assert_ne!(positions(&spiral), at);
}

#[cfg(feature = "front-canvas")]
#[test]
fn wheel_keeps_the_node_under_the_pointer_and_lost_capture_ends_a_pan() {
    use cambium::PointerPhase::*;
    let mut h = Host::new(model(), 820, 600);
    let point = |h: &Host| tier_view(h).swatch().projected_positions()[0].1;
    let at = point(&h);
    let before = h.view.camera_bookmark().unwrap();
    h.view.apply(MereViewEvent::CameraZoom(at, -40.));
    assert!(h.view.camera_bookmark().unwrap().zoom > before.zoom);
    let zoomed = point(&h);
    assert!((zoomed.0 - at.0).abs() < 0.01 && (zoomed.1 - at.1).abs() < 0.01);
    h.view.apply(MereViewEvent::CameraPointer(Down, (70., 95.)));
    h.view
        .apply(MereViewEvent::CameraPointer(Move, (110., 65.)));
    h.view
        .apply(MereViewEvent::CameraPointer(Move, (150., 65.)));
    h.view
        .apply(MereViewEvent::CameraPointer(Cancel, (150., 65.)));
    let panned = point(&h);
    assert_ne!(panned, zoomed);
    h.view
        .apply(MereViewEvent::CameraPointer(Move, (245., 165.)));
    assert_eq!(point(&h), panned);
    h.view.restore_camera(before);
    assert_eq!(point(&h), at);
}

#[cfg(feature = "front-physics")]
#[test]
fn reading_the_leaf_does_not_advance_the_displayed_targets() {
    let mut active = model();
    active.physics = true;
    let h = Host::new(active, 820, 600);
    let before = tier_view(&h).swatch();
    for _ in 0..2 {
        let _ = tier_view(&h).paint_leaf(|_| sprigging::ColorF {
            r: 0.2,
            g: 0.3,
            b: 0.4,
            a: 1.,
        });
        assert_eq!(tier_view(&h).swatch(), before);
    }
}
