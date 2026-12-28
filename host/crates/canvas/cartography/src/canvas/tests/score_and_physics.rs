use super::*;

fn one_item_score(id: uuid::Uuid, representation: sceno::Representation) -> sceno::Score {
    let mut score = sceno::Score::new(sceno::Arrangement::Spiral(sceno::Spiral::default()));
    score.items.push(sceno::ScoreItem {
        source: sceno::SourceRef::new(crate::MERE_GRAPH_ADAPTER, id.to_string()),
        ordinal: 0,
        footprint: sceno::Footprint::Circle { radius: 18.0 },
        representation,
        placement: sceno::Placement::Ordinal,
        layer: 0,
        visible: true,
        axis: None,
        embedding: None,
        weight: None,
    });
    score
}

#[test]
fn projection_score_rebinds_representation_and_graph_swap_clears_it() {
    let mut canvas = Canvas::new();
    let key = canvas.visit("https://representation.example");
    let id = canvas.graph().get_node(key).unwrap().id;
    canvas.set_projection_score(Some(one_item_score(id, sceno::Representation::LivePane)));
    assert_eq!(
        canvas.projection_representation(key),
        Some(&sceno::Representation::LivePane),
        "the opaque score source is rebound at the product boundary",
    );

    canvas.set_graph(Graph::new());
    assert!(canvas.projection_score().is_none());
    assert!(canvas.projection_representations.is_empty());
}

#[test]
fn score_representation_changes_the_class_painted_by_frame() {
    let mut canvas = Canvas::new();
    let key = canvas.visit("https://face.example");
    let id = canvas.graph().get_node(key).unwrap().id;
    let ns = Namespace::from("");
    let class = LocalName::from("class");

    for (representation, expected) in [
        (sceno::Representation::Glyph, "gnode-representation-glyph"),
        (sceno::Representation::Card, "gnode-representation-card"),
        (
            sceno::Representation::LivePane,
            "gnode-representation-live-pane",
        ),
    ] {
        canvas.set_projection_score(Some(one_item_score(id, representation)));
        canvas.frame(800, 600);
        let gnode = canvas.page_element(key).unwrap();
        let painted = canvas
            .node_document
            .dom()
            .attribute(gnode, &ns, &class)
            .expect("frame assigns a gnode class");
        assert!(
            painted
                .split_ascii_whitespace()
                .any(|class| class == expected),
            "the score rung must reach the painted DOM class: {painted}",
        );
    }
}

#[test]
fn a_playing_arrangement_springs_only_its_anchored_items() {
    let mut canvas = Canvas::new();
    canvas.visit("https://pull-a.example");
    canvas.visit("https://pull-b.example");
    let keys: Vec<_> = canvas.graph().nodes().map(|(k, _)| k).collect();
    let slots: Vec<_> = keys
        .iter()
        .enumerate()
        .map(|(i, k)| (*k, PortablePoint::new(i as f32 * 40.0, 0.0)))
        .collect();

    canvas.set_physics_paused(true);
    canvas.set_layout_strategy(Some("phyllotaxis.default".to_string()));
    canvas.apply_strategy_positions(&slots);
    canvas.set_arrangement_role(seiche::Role::Anchored);
    assert!(canvas.physics_paused());
    assert_eq!(canvas.physics.anchor_count(), 0, "paused needs no spring");

    canvas.set_physics_paused(false);
    assert_eq!(
        canvas.physics.anchor_count(),
        slots.len(),
        "a playing anchored arrangement springs its slots"
    );

    canvas.set_arrangement_role(seiche::Role::Seeded);
    assert_eq!(canvas.physics.anchor_count(), 0, "seeded, no springs");
    assert_eq!(
        canvas.layout_strategy(),
        Some("phyllotaxis.default"),
        "the arrangement stays selected either way"
    );
}

#[test]
fn physics_is_global_and_composes_with_any_arrangement() {
    let mut canvas = Canvas::new();
    canvas.visit("https://phys-a.example");
    canvas.visit("https://phys-b.example");
    assert!(!canvas.physics_paused(), "runs by default");

    canvas.set_layout_strategy(Some("phyllotaxis.default".to_string()));
    assert!(canvas.physics_paused(), "an arrangement pauses by default");

    canvas.set_physics_paused(false);
    assert!(!canvas.physics_paused());
    assert_eq!(
        canvas.layout_strategy(),
        Some("phyllotaxis.default"),
        "playing physics does not deselect the arrangement"
    );

    canvas.set_layout_strategy(None);
    assert!(!canvas.physics_paused(), "reverting resumes");
    canvas.set_physics_paused(true);
    assert!(canvas.physics_paused() && canvas.layout_strategy().is_none());
}

#[test]
fn a_restored_score_survives_the_hosts_next_recompute_check() {
    let mut canvas = Canvas::new();
    let first = canvas.visit("https://hold-first.example");
    let second = canvas.visit("https://hold-second.example");
    let ids = [
        canvas.graph().get_node(first).unwrap().id,
        canvas.graph().get_node(second).unwrap().id,
    ];
    let mut score = sceno::Score::new(sceno::Arrangement::Spiral(sceno::Spiral::default()));
    score.items = ids
        .into_iter()
        .enumerate()
        .map(|(ordinal, id)| sceno::ScoreItem {
            source: sceno::SourceRef::new(crate::MERE_GRAPH_ADAPTER, id.to_string()),
            ordinal: ordinal as u32,
            footprint: sceno::Footprint::Circle { radius: 18.0 },
            representation: sceno::Representation::Glyph,
            placement: sceno::Placement::Ordinal,
            layer: 0,
            visible: true,
            axis: None,
            embedding: None,
            weight: None,
        })
        .collect();
    assert!(canvas.restore_projection_score(score));

    assert!(
        !canvas.needs_strategy_recompute("phyllotaxis.default", 800, 600, None),
        "the restored score holds the layout through the host's next check"
    );

    canvas.visit("https://hold-third.example");
    assert!(
        canvas.needs_strategy_recompute("phyllotaxis.default", 800, 600, None),
        "a graph change releases the restored score's claim"
    );
}
