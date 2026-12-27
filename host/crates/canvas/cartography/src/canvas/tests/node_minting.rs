use super::*;

#[test]
fn visit_adds_a_linked_node_and_selects_it() {
    let mut canvas = Canvas::new();
    let a = canvas.visit("mere://welcome");
    assert_eq!(
        canvas.graph.nodes().count(),
        1,
        "the first visit seeds the root node"
    );
    assert!(canvas.selected.contains(&a), "the visited node is selected");

    let b = canvas.visit("https://example.com");
    assert_eq!(canvas.graph.nodes().count(), 2, "a fresh URL adds a node");
    assert_ne!(a, b);
    assert!(
        canvas.selected.contains(&b) && !canvas.selected.contains(&a),
        "selection moves to the newly visited node",
    );
    let from = canvas.graph.shown_resource_id(a).unwrap();
    let to = canvas.graph.shown_resource_id(b).unwrap();
    assert_ne!(from, to);
    let (handle, payload) = canvas
        .graph
        .projected_relations_between(a, b)
        .next()
        .unwrap();
    assert!(matches!(handle, kernel::graph::RelationKey::Resource(_)));
    assert!(
        payload.has_relation(&mere::model::RelationSelector::predicate(
            mere::profile::core::iri(mere::profile::core::ids::REL_HYPERLINK)
        ))
    );
    assert!(canvas.graph.find_resource_edge_key(from, to).is_some());
    assert!(canvas.graph.find_edge_key(a, b).is_none());
    assert_eq!(
        canvas.view.len(),
        2,
        "the layout grew a node for the new browse target"
    );
}

#[test]
fn ingest_graph_merges_nodes_and_grows_the_sim() {
    let mut canvas = Canvas::new();
    canvas.visit("mere://seed");
    let before = canvas.graph.nodes().count();
    let changed = canvas.ingest_graph(|g| {
        let a = g.add_node("mere://x".to_string(), Default::default());
        let b = g.add_node("mere://y".to_string(), Default::default());
        let _ = g.assert_relation(a, b, hyperlink());
        true
    });
    assert!(changed, "a mutating closure reports a change");
    assert_eq!(
        canvas.graph.nodes().count(),
        before + 2,
        "both ingested nodes joined"
    );
    assert!(canvas.graph.get_node_by_url("mere://x").is_some());
    assert_eq!(
        canvas.view.len(),
        before + 2,
        "the layout grew a node per ingested node"
    );
    let _ = canvas.frame(800, 600);
    assert!(
        !canvas.ingest_graph(|_| false),
        "no-op mutation reports no change"
    );
}

#[test]
fn open_as_new_node_mints_distinct_node_with_navigated_from_edge() {
    let mut canvas = Canvas::new();
    let a = canvas.visit("https://example.com");
    let a_id = canvas.graph().get_node(a).unwrap().id;
    let before_nodes = canvas.graph().nodes().count();
    let before_edges = canvas.graph().resource_relations().count();
    let origin_resource = canvas.graph().shown_resource_id(a).unwrap();

    let new_id = canvas.open_member_as_new_node(Some(a_id), "https://example.com");
    assert_ne!(
        new_id, a_id,
        "a new browsing surface, not the deduped origin"
    );
    assert_eq!(
        canvas.graph().nodes().count(),
        before_nodes + 1,
        "a node was minted"
    );
    assert_eq!(
        canvas.graph().resource_relations().count(),
        before_edges + 1,
        "a navigated-from edge links it back to the origin",
    );
    assert_eq!(
        canvas.focused_member(),
        Some(new_id),
        "the new node is focused"
    );
    let (new_key, _) = canvas.graph().get_node_by_id(new_id).unwrap();
    assert_eq!(
        canvas.graph().shown_resource_id(new_key),
        Some(origin_resource)
    );
    let (handle, payload) = canvas
        .graph()
        .projected_relations_between(a, new_key)
        .next()
        .unwrap();
    assert!(matches!(handle, kernel::graph::RelationKey::Resource(_)));
    assert!(
        payload.has_relation(&mere::model::RelationSelector::predicate(
            mere::profile::core::iri(mere::profile::core::ids::REL_HYPERLINK)
        ))
    );
    assert!(
        canvas
            .graph()
            .find_resource_edge_key(origin_resource, origin_resource)
            .is_some()
    );
    assert!(canvas.graph().find_edge_key(a, new_key).is_none());
    assert_eq!(
        canvas
            .graph()
            .node_history_semantic_summary(new_key)
            .current_url
            .as_deref(),
        Some("https://example.com"),
        "the minted node carries its opening page as its first visit",
    );

    let edges_now = canvas.graph().resource_relations().count();
    let orphan = canvas.open_member_as_new_node(None, "https://orphan.example");
    assert_ne!(orphan, new_id);
    assert_eq!(
        canvas.graph().resource_relations().count(),
        edges_now,
        "an origin-less open mints no navigated-from edge",
    );
}

#[test]
fn add_node_at_mints_an_unlinked_node_at_the_cursor_world_point() {
    let mut canvas = Canvas::new();
    canvas.camera.offset = (100.0, 50.0);
    canvas.camera.zoom = 2.0;
    let before_nodes = canvas.graph().nodes().count();
    let before_edges = canvas.graph().relations().count();

    let id = canvas.add_node_at((300.0, 150.0), "mere://welcome");
    assert_eq!(
        canvas.graph().nodes().count(),
        before_nodes + 1,
        "a node was added"
    );
    assert_eq!(
        canvas.graph().relations().count(),
        before_edges,
        "the add-node is unlinked (no navigated-from edge)",
    );
    assert_eq!(
        canvas.focused_url(),
        Some("mere://welcome"),
        "the new node is selected"
    );

    let (key, _) = canvas.graph().get_node_by_id(id).unwrap();
    let pos = canvas
        .view
        .position_of(key)
        .expect("the new node has a position");
    assert!(
        (pos.x - 100.0).abs() < 0.5,
        "minted at the cursor world x, got {pos:?}"
    );
    assert!(
        (pos.y - 50.0).abs() < 0.5,
        "minted at the cursor world y, got {pos:?}"
    );
}

#[test]
fn add_field_at_places_a_region_field_at_the_cursor_world_point() {
    use kernel::graph::{CouplingResponse, FieldExtent, FieldId};
    let mut canvas = Canvas::new();
    canvas.camera.offset = (100.0, 50.0);
    canvas.camera.zoom = 2.0;
    let before = canvas.graph().fields().count();
    let before_couplings = canvas.graph().couplings().count();

    let id = canvas.add_field_at((300.0, 150.0));
    assert_eq!(
        canvas.graph().fields().count(),
        before + 1,
        "a field was placed"
    );

    let field = canvas
        .graph()
        .field(FieldId::from_uuid(id))
        .expect("the placed field exists by id");
    let FieldExtent::Region {
        min_x,
        min_y,
        max_x,
        max_y,
    } = field.extent
    else {
        panic!(
            "a placed field carries a Region extent, got {:?}",
            field.extent
        );
    };
    assert!(
        ((min_x + max_x) / 2.0 - 100.0).abs() < 0.5,
        "centered at world x, got {min_x}..{max_x}"
    );
    assert!(
        ((min_y + max_y) / 2.0 - 50.0).abs() < 0.5,
        "centered at world y, got {min_y}..{max_y}"
    );

    assert_eq!(
        canvas.graph().couplings().count(),
        before_couplings + 1,
        "a default gather coupling was placed with the field"
    );
    let coupling = canvas
        .graph()
        .couplings_for_field(FieldId::from_uuid(id))
        .next()
        .expect("a coupling targets the placed field");
    assert!(
        matches!(coupling.response, CouplingResponse::RepelFromMax),
        "the default coupling gathers toward the disk peak, got {:?}",
        coupling.response
    );
}

#[test]
fn toggle_select_member_builds_a_multi_selection() {
    let mut canvas = Canvas::new();
    let _a = canvas.visit("https://a.test");
    let b = canvas.visit("https://b.test");
    let b_id = canvas.graph().get_node(b).unwrap().id;

    assert!(canvas.select_by_url("https://a.test"));
    assert_eq!(canvas.selected_members().len(), 1);
    assert!(
        canvas.toggle_select_member(b_id),
        "a known member toggles in"
    );
    assert_eq!(
        canvas.selected_members().len(),
        2,
        "the selection grew to the pair"
    );
    assert!(
        canvas.assert_selected_relation(mere::profile::core::iri(
            mere::profile::core::ids::REL_USER_GROUPED
        )),
        "the two-node selection can be related",
    );

    assert!(canvas.toggle_select_member(b_id));
    assert_eq!(
        canvas.selected_members().len(),
        1,
        "toggling off shrinks back"
    );
    assert!(
        !canvas.toggle_select_member(uuid::Uuid::new_v4()),
        "unknown member → false"
    );
    assert_eq!(
        canvas.selected_members().len(),
        1,
        "and leaves the selection intact"
    );
}

#[test]
fn assert_selected_relation_links_exactly_two_selected_nodes() {
    let mut canvas = Canvas::new();
    let a = canvas.open_member_as_new_node(None, "https://a.test");
    let b = canvas.open_member_as_new_node(None, "https://b.test");
    let edges_before = canvas.graph().relations().count();
    let ak = canvas.graph().get_node_by_id(a).unwrap().0;
    let bk = canvas.graph().get_node_by_id(b).unwrap().0;

    canvas.selected.clear();
    canvas.selected.insert(ak);
    assert!(!canvas.assert_selected_relation(mere::profile::core::iri(
        mere::profile::core::ids::REL_USER_GROUPED
    )));
    assert_eq!(canvas.graph().relations().count(), edges_before);

    canvas.selected.insert(bk);
    assert!(canvas.assert_selected_relation(mere::profile::core::iri(
        mere::profile::core::ids::REL_USER_GROUPED
    )));
    assert_eq!(
        canvas.graph().relations().count(),
        edges_before + 1,
        "exactly one edge is created between the pair",
    );

    assert!(canvas.assert_selected_relation(mere::profile::core::iri(
        mere::profile::core::ids::REL_USER_GROUPED
    )));
    assert_eq!(canvas.graph().relations().count(), edges_before + 1);
}

#[test]
fn tag_selected_inserts_the_trimmed_tag_on_every_selected_node() {
    let mut canvas = Canvas::new();
    let a = canvas.open_member_as_new_node(None, "https://a.test");
    let b = canvas.open_member_as_new_node(None, "https://b.test");
    let ak = canvas.graph().get_node_by_id(a).unwrap().0;
    let bk = canvas.graph().get_node_by_id(b).unwrap().0;
    canvas.selected.clear();
    canvas.selected.insert(ak);
    canvas.selected.insert(bk);
    assert_eq!(
        canvas.tag_selected("  reading  "),
        2,
        "both nodes newly tagged"
    );
    assert_eq!(canvas.tag_selected("reading"), 0, "re-tag is idempotent");
    assert_ne!(
        canvas.graph().shown_resource_id(ak),
        canvas.graph().shown_resource_id(bk)
    );
    assert!(
        canvas
            .graph()
            .node_content_tags(ak)
            .unwrap()
            .contains("reading")
    );
    assert!(
        canvas
            .graph()
            .node_content_tags(bk)
            .unwrap()
            .contains("reading")
    );
    assert!(canvas.graph().node_tags(ak).unwrap().is_empty());
    assert!(canvas.graph().node_tags(bk).unwrap().is_empty());
    assert_eq!(canvas.tag_selected("   "), 0, "blank tag is ignored");
}

#[test]
fn member_tagging_shares_content_between_duplicate_urls() {
    let mut canvas = Canvas::new();
    let first = canvas.open_member_as_new_node(None, "https://same.test");
    let second = canvas.open_member_as_new_node(None, "https://same.test");
    let other = canvas.open_member_as_new_node(None, "https://other.test");

    assert!(canvas.tag_node(second, "unread"));
    let first_key = canvas.graph().get_node_by_id(first).unwrap().0;
    let second_key = canvas.graph().get_node_by_id(second).unwrap().0;
    let other_key = canvas.graph().get_node_by_id(other).unwrap().0;
    let shared = canvas.graph().shown_resource_id(first_key).unwrap();
    assert_ne!(first, second);
    assert_eq!(canvas.graph().shown_resource_id(second_key), Some(shared));
    assert_ne!(canvas.graph().shown_resource_id(other_key), Some(shared));
    assert!(
        canvas
            .graph()
            .node_content_tags(first_key)
            .unwrap()
            .contains("unread")
    );
    assert!(
        canvas
            .graph()
            .node_content_tags(second_key)
            .unwrap()
            .contains("unread")
    );
    assert!(
        !canvas
            .graph()
            .node_content_tags(other_key)
            .unwrap()
            .contains("unread")
    );
    assert!(canvas.graph().node_tags(first_key).unwrap().is_empty());
    assert!(canvas.graph().node_tags(second_key).unwrap().is_empty());
    assert!(!canvas.tag_node(uuid::Uuid::new_v4(), "unknown"));
    assert!(
        !canvas
            .graph()
            .node_content_tags(first_key)
            .unwrap()
            .contains("unknown")
    );

    assert!(canvas.untag_node(second, "unread"));
    assert!(
        !canvas
            .graph()
            .node_content_tags(second_key)
            .unwrap()
            .contains("unread")
    );
    assert!(
        !canvas
            .graph()
            .node_content_tags(first_key)
            .unwrap()
            .contains("unread")
    );
    assert_eq!(canvas.graph().shown_resource_id(first_key), Some(shared));
    assert_eq!(canvas.graph().shown_resource_id(second_key), Some(shared));
}

#[test]
fn recover_node_restores_the_original_identity() {
    let mut canvas = Canvas::new();
    let original = canvas.open_member_as_new_node(None, "https://recovered.test");
    let original_key = canvas.graph().get_node_by_id(original).unwrap().0;
    let original_resource = canvas.graph().shown_resource_id(original_key).unwrap();
    canvas.remove_focused().expect("the fresh node is focused");
    assert!(
        canvas.graph().get_node_by_id(original).is_none(),
        "deleted from the graph"
    );
    let before = canvas.graph().nodes().count();

    let id = canvas.recover_node(
        original,
        "https://recovered.test",
        Some("Recovered Page"),
        &["reading".to_string(), "archived".to_string()],
    );
    assert_eq!(id, original, "recovery restores the ORIGINAL member id");
    assert_eq!(
        canvas.graph().nodes().count(),
        before + 1,
        "a node was re-minted"
    );
    let (key, node) = canvas.graph().get_node_by_id(original).unwrap();
    assert_eq!(node.url(), "https://recovered.test", "the url is restored");
    assert_eq!(node.title, "Recovered Page", "the title is restored");
    assert_eq!(
        canvas.graph().shown_resource_id(key),
        Some(original_resource)
    );
    assert!(canvas.graph().node_tags(key).unwrap().is_empty());
    let tags = canvas.graph().node_content_tags(key).unwrap();
    assert!(
        tags.contains("reading") && tags.contains("archived"),
        "both tags restored"
    );

    let again = canvas.recover_node(original, "https://recovered.test", None, &[]);
    assert_eq!(again, original);
    assert_eq!(
        canvas.graph().nodes().count(),
        before + 1,
        "no twin node under one identity"
    );

    let id2 = canvas.recover_node(uuid::Uuid::new_v4(), "https://untitled.test", None, &[]);
    assert!(
        canvas.graph().get_node_by_id(id2).is_some(),
        "the untitled node re-mints"
    );
}
