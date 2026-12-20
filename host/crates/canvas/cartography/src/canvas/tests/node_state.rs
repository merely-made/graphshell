use super::*;

#[test]
fn remove_focused_drops_the_node_and_reports_its_id() {
    let mut canvas = Canvas::new();
    canvas.visit("https://a.example");
    canvas.visit("https://b.example");
    let before = canvas.graph().nodes().count();
    let removed = canvas.remove_focused();
    assert!(
        removed.is_some(),
        "the focused node is removed and its id returned"
    );
    assert_eq!(
        canvas.graph().nodes().count(),
        before - 1,
        "the graph shrinks by one"
    );
    assert!(
        canvas
            .graph()
            .get_node_by_url("https://b.example")
            .is_none(),
        "the node is gone"
    );
    assert_eq!(canvas.focused_url(), None, "the selection clears");
    assert_eq!(
        canvas.view.len(),
        before - 1,
        "the removed node is reconciled out of the layout"
    );
    assert!(canvas.remove_focused().is_none(), "no focus → no removal");
}

#[test]
fn hide_selected_edges_then_show_all_round_trips() {
    let mut canvas = Canvas::new();
    canvas.visit("https://a.example");
    canvas.visit("https://b.example");
    let a = canvas
        .graph()
        .get_node_by_url("https://a.example")
        .unwrap()
        .0;
    let b = canvas
        .graph()
        .get_node_by_url("https://b.example")
        .unwrap()
        .0;
    canvas.selected_links.insert(scenograph::link::LinkKey::new(
        scenograph::link::LinkStratum::Surface,
        canvas.graph().get_node(a).unwrap().id.to_string(),
        canvas.graph().get_node(b).unwrap().id.to_string(),
    ));

    assert_eq!(
        canvas.hide_selected_edges(),
        1,
        "the selected edge is hidden"
    );
    assert!(
        canvas.selected_links.is_empty(),
        "hiding clears the selection"
    );
    assert_eq!(canvas.hidden_link_keys().len(), 1);
    assert!(
        canvas.graph().projected_relations().count() >= 1,
        "the relation is not deleted"
    );

    assert_eq!(
        canvas.show_all_edges(),
        1,
        "show-all reveals the hidden edge"
    );
    assert!(canvas.hidden_link_keys().is_empty());
}

#[test]
fn set_node_states_resolves_uuids_to_keys() {
    let mut canvas = Canvas::new();
    canvas.visit("https://a.example");
    let (key, id) = {
        let (k, n) = canvas.graph().get_node_by_url("https://a.example").unwrap();
        (k, n.id)
    };
    let mut states = HashMap::new();
    states.insert(id, NodeState::Open);
    canvas.set_node_states(states);
    assert_eq!(
        canvas.node_states.get(&key),
        Some(&NodeState::Open),
        "uuid resolves to its key"
    );

    let mut other = HashMap::new();
    other.insert(uuid::Uuid::from_u128(0xdead_beef), NodeState::Closed);
    canvas.set_node_states(other);
    assert!(
        canvas.node_states.is_empty(),
        "an unknown node id is dropped"
    );
}

#[test]
fn set_node_shapes_resolves_uuids_to_keys() {
    let mut canvas = Canvas::new();
    canvas.visit("https://a.example");
    let (key, id) = {
        let (k, n) = canvas.graph().get_node_by_url("https://a.example").unwrap();
        (k, n.id)
    };
    let mut shapes = HashMap::new();
    shapes.insert(id, NodeShape::Circle);
    canvas.set_node_shapes(shapes);
    assert_eq!(
        canvas.node_shapes.get(&key),
        Some(&NodeShape::Circle),
        "uuid resolves to its key"
    );

    let mut other = HashMap::new();
    other.insert(uuid::Uuid::from_u128(0xdead_beef), NodeShape::RoundedSquare);
    canvas.set_node_shapes(other);
    assert!(
        canvas.node_shapes.is_empty(),
        "an unknown node id is dropped"
    );
}

#[test]
fn connected_members_reaches_the_whole_trail() {
    let mut canvas = Canvas::new();
    let a = canvas.visit("https://a.example");
    canvas.visit("https://b.example");
    canvas.visit("https://c.example");
    let a_id = canvas.graph().get_node(a).unwrap().id;
    let comp = canvas.connected_members(a_id);
    assert_eq!(
        comp.len(),
        3,
        "the a — b — c trail is one connected component"
    );
    assert_eq!(comp.first(), Some(&a_id), "BFS leads with the queried node");
    assert!(
        canvas
            .connected_members(uuid::Uuid::from_u128(0xabcd))
            .is_empty(),
        "an unknown member yields nothing",
    );
}

#[test]
fn connected_members_joins_surfaces_showing_the_same_resource() {
    let mut graph = Graph::new();
    let a = kernel::graph::apply::add_node(
        &mut graph,
        Some(uuid::Uuid::from_u128(101)),
        "https://EXAMPLE.test:443/page#first".into(),
        Default::default(),
    );
    let alias = kernel::graph::apply::add_node(
        &mut graph,
        Some(uuid::Uuid::from_u128(102)),
        "https://example.test/page#second".into(),
        Default::default(),
    );
    let other = kernel::graph::apply::add_node(
        &mut graph,
        Some(uuid::Uuid::from_u128(103)),
        "https://example.test/other".into(),
        Default::default(),
    );
    let [a_id, alias_id, other_id] = [a, alias, other].map(|key| graph.get_node(key).unwrap().id);
    assert_eq!(graph.shown_resource_id(a), graph.shown_resource_id(alias));
    assert_ne!(graph.shown_resource_id(a), graph.shown_resource_id(other));
    let canvas = Canvas::with_graph(graph);
    assert_eq!(canvas.connected_members(a_id), vec![a_id, alias_id]);
    assert_eq!(canvas.connected_members(alias_id), vec![alias_id, a_id]);
    assert_eq!(canvas.connected_members(other_id), vec![other_id]);
}

#[test]
fn selected_members_reflects_the_selection() {
    let mut canvas = Canvas::new();
    let a = canvas.visit("https://a.example");
    let a_id = canvas.graph().get_node(a).unwrap().id;
    assert_eq!(canvas.selected_members(), vec![a_id]);
}

#[test]
fn size_tiers_step_snap_and_clamp() {
    let a_id = uuid::Uuid::from_u128(0xb);
    let mut g = Graph::new();
    g.add_node_with_id(
        a_id,
        "https://a.example".to_string(),
        PortablePoint::new(0.0, 0.0),
    );
    let mut canvas = Canvas::with_graph(g);
    let (key, _) = canvas.graph().get_node_by_id(a_id).unwrap();

    assert_eq!(canvas.node_size_tier(key), 1);
    assert_eq!(canvas.step_node_size_tier(a_id, 1), 2);
    assert_eq!(canvas.node_size(key), crate::canvas::SIZE_TIERS[2]);
    assert_eq!(canvas.step_node_size_tier(a_id, -5), 0);
    assert_eq!(canvas.node_size(key), crate::canvas::SIZE_TIERS[0]);
}

#[test]
fn node_size_drives_the_pick_radius() {
    let mut canvas = Canvas::new();
    let id = canvas.add_node_at((0.0, 0.0), "mere://big");
    let (key, _) = canvas.graph().get_node_by_id(id).unwrap();
    let center = canvas
        .view
        .position_of(key)
        .expect("the new node has a position");

    let probe = euclid::default::Point2D::new(center.x + 30.0, center.y);
    assert!(
        canvas.view.hit_test(probe).is_none(),
        "default footprint shouldn't reach 30px out"
    );

    canvas.set_node_size(id, 80.0);
    assert_eq!(
        canvas.view.hit_test(probe),
        Some(key),
        "the grown face grabs from 30px out"
    );

    canvas.clear_node_size(id);
    assert!(
        canvas.view.hit_test(probe).is_none(),
        "cleared footprint reverts to the default"
    );
}

#[test]
fn alt_left_drag_orbits_the_camera() {
    let mut canvas = Canvas::new();
    let (yaw0, tilt0) = (canvas.yaw(), canvas.tilt());

    canvas.set_alt(true);
    canvas.pointer_down(PointerButton::Left, 400.0, 300.0);
    canvas.cursor_moved(500.0, 360.0);
    assert!(canvas.yaw() != yaw0, "horizontal Alt+drag yawed the camera");
    assert!(canvas.tilt() < tilt0, "downward Alt+drag reclined the tilt");

    canvas.pointer_up(PointerButton::Left, 500.0, 360.0);
    let (yaw1, tilt1) = (canvas.yaw(), canvas.tilt());
    canvas.cursor_moved(600.0, 420.0);
    assert_eq!(
        (canvas.yaw(), canvas.tilt()),
        (yaw1, tilt1),
        "no orbit after the drag ends"
    );

    canvas.set_alt(false);
    let yaw2 = canvas.yaw();
    canvas.pointer_down(PointerButton::Left, 100.0, 100.0);
    canvas.cursor_moved(220.0, 160.0);
    assert_eq!(canvas.yaw(), yaw2, "a non-Alt left drag does not orbit");
}
