use super::*;

#[test]
fn an_outline_tells_a_moved_page_from_a_changed_graph() {
    let mut graph = Graph::new();
    let at = |x: f32| PortablePoint::new(x, 0.0);
    let pages: Vec<_> = (0..4)
        .map(|page| graph.add_node(format!("https://{page}.test/"), at(page as f32)))
        .collect();
    for (from, to) in [(0, 1), (1, 0), (2, 1), (3, 3)] {
        graph.assert_relation(pages[from], pages[to], hyperlink());
    }
    let mut canvas = Canvas::with_graph(graph);
    let mut held = MapOutline::default();
    assert_eq!(canvas.outline(&mut held), OutlineChange::Pages);
    assert_eq!(held.links(), [(0, 1), (1, 2)]);
    let (drawn, _) = canvas.minimap_geometry();
    assert_eq!(drawn.len(), 4);
    for (id, place, ..) in drawn {
        let page = canvas.graph().get_node_key_by_id(id).unwrap();
        assert_eq!(held.place(page), Some(place));
        assert_eq!(held.places().nth(page.index()), Some(Some(place)));
    }
    assert_eq!(canvas.outline(&mut held), OutlineChange::Nothing);

    canvas.view.set_position(pages[2], at(70.0));
    assert_eq!(canvas.outline(&mut held), OutlineChange::Places);
    assert_eq!(held.place(pages[2]), Some((70.0, 0.0)));

    canvas.ingest_graph(|graph| graph.remove_node(pages[1]));
    assert_eq!(canvas.outline(&mut held), OutlineChange::Pages);
    assert_eq!(held.place(pages[1]), None);
    assert!(held.links().is_empty());
    assert_eq!(held.places().flatten().count(), 3);
}

#[test]
fn the_first_page_selected_leads_until_it_is_let_go() {
    let mut canvas = Canvas::with_sample_graph();
    canvas.set_selected_members(&[]);
    assert_eq!(canvas.first_selected(), None);
    let graph = canvas.graph();
    let pages: Vec<_> = graph.nodes().map(|(key, page)| (key, page.id)).collect();
    canvas.set_selected_members(&[pages[2].1, pages[0].1, pages[1].1]);
    assert_eq!(canvas.first_selected(), Some(pages[2].0));
    canvas.set_selected_members(&[pages[1].1]);
    assert_eq!(canvas.first_selected(), Some(pages[1].0));
}
