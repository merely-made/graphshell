use super::*;
use kernel::graph::fixtures::GraphFixtures;
use kernel::graph::{
    COUPLING_VOCAB, Coupling, CouplingId, CouplingResponse, Field, FieldDefinition, FieldId,
    NodeSelector, ScalarField,
};
use paint_list_api::{PaintCmd, PaintList};
use uuid::Uuid;

fn node(g: &mut Graph, id: u128, x: f32, y: f32) -> kernel::graph::NodeKey {
    let _ = (x, y);
    g.add_node_with_id(
        Uuid::from_u128(id),
        format!("mere://{id}"),
        PortablePoint::new(x, y),
    )
}

fn draw_rect_count(list: &CanvasPaintList) -> usize {
    list.commands()
        .iter()
        .filter(|c| matches!(c, PaintCmd::DrawRect(_)))
        .count()
}

#[test]
fn projection_from_graph_is_structural_and_dedupes_edges() {
    let mut g = Graph::new();
    let a = node(&mut g, 1, 10.0, 20.0);
    let b = node(&mut g, 2, 30.0, 40.0);
    let _ = g.assert_relation(a, b, hyperlink());
    let _ = g.assert_relation(b, a, hyperlink());

    let p = projection_from_graph(&g);
    assert_eq!(p.nodes.len(), 2);
    let pa = p.nodes.iter().find(|n| n.node == a).unwrap();
    assert_eq!(pa.position, PortablePoint::zero());
    assert_eq!(
        p.edges.len(),
        1,
        "the bidirectional pair de-dupes to one edge"
    );
}

#[test]
fn empty_graph_projects_empty() {
    let p = projection_from_graph(&Graph::new());
    assert!(p.nodes.is_empty() && p.edges.is_empty());
}

#[test]
fn projection_from_positions_places_live_nodes_and_parks_the_rest() {
    let mut g = Graph::new();
    let a = node(&mut g, 1, 10.0, 20.0);
    let b = node(&mut g, 2, 30.0, 40.0);
    let live = move |k: NodeKey| (k == a).then_some(PortablePoint::new(99.0, 99.0));
    let p = projection_from_positions(&g, live);

    let pa = p.nodes.iter().find(|n| n.node == a).unwrap();
    let pb = p.nodes.iter().find(|n| n.node == b).unwrap();
    assert_eq!(
        pa.position,
        PortablePoint::new(99.0, 99.0),
        "a uses the live position"
    );
    assert_eq!(
        pb.position,
        PortablePoint::zero(),
        "b has no live position → parks at the origin"
    );
    assert_eq!(p.metadata.strategy_id.as_deref(), Some("canvas.live"));
}

#[test]
fn canvas_paint_list_composes_nodes_and_a_visual_overlay() {
    let mut g = Graph::new();
    node(&mut g, 1, 0.0, 0.0);

    let baseline = canvas_paint_list(
        &g,
        DeviceIntSize::new(200, 200),
        Camera::default(),
        &ScenePaintStyle::default(),
        0,
    );
    assert_eq!(draw_rect_count(&baseline), 1, "node rect only");

    let fid = FieldId::from_uuid(Uuid::from_u128(0xF1));
    g.add_field(Field::new(
        fid,
        FieldDefinition::Scalar(ScalarField::gaussian_at(0.0, 0.0, 50.0)),
    ));
    g.add_coupling(Coupling::new(
        CouplingId::from_uuid(Uuid::from_u128(1)),
        fid,
        NodeSelector::All,
        CouplingResponse::open(format!("{COUPLING_VOCAB}visual/halo")),
        1.0,
    ));

    let with_halo = canvas_paint_list(
        &g,
        DeviceIntSize::new(200, 200),
        Camera::default(),
        &ScenePaintStyle::default(),
        0,
    );
    assert_eq!(
        draw_rect_count(&with_halo),
        2,
        "node rect + the resolved visual/halo overlay"
    );
    assert!(matches!(
        with_halo.commands().last(),
        Some(PaintCmd::PopTransform)
    ));
}

#[test]
fn projected_edges_dedup_per_pair_and_weight_by_multiplicity() {
    let mut g = Graph::new();
    let a = node(&mut g, 1, 0.0, 0.0);
    let b = node(&mut g, 2, 1.0, 0.0);
    let c = node(&mut g, 3, 2.0, 0.0);
    let _ = g.assert_relation(a, b, hyperlink());
    let _ = g.assert_relation(b, c, hyperlink());
    let edges = projected_undirected_edges(&g);
    assert_eq!(edges.len(), 2, "one edge per connected pair");
    assert!(
        edges.iter().all(|e| (e.weight - 1.0).abs() < 1e-6),
        "a single-link pair is unit weight"
    );

    let mut g2 = Graph::new();
    let x = node(&mut g2, 10, 0.0, 0.0);
    let y = node(&mut g2, 11, 1.0, 0.0);
    let _ = g2.assert_relation(x, y, hyperlink());
    let _ = g2.assert_relation(y, x, hyperlink());
    let edges = projected_undirected_edges(&g2);
    assert_eq!(edges.len(), 1, "still one edge for the pair");
    assert!(
        (edges[0].weight - 2.0).abs() < 1e-6,
        "two relations on the pair => weight 2"
    );
}

fn hyperlink() -> kernel::graph::RelationClaim {
    kernel::graph::RelationClaim::of(mere::profile::core::ids::REL_HYPERLINK)
}
