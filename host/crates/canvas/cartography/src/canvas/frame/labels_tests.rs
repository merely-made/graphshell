use euclid::default::{Box2D, Point2D};
use kernel::geometry::PortablePoint;
use kernel::graph::{Graph, NodeKey, apply};

use super::*;
use layout_dom_api::LayoutDom;

fn key(i: u32) -> NodeKey {
    NodeKey::new(i as usize)
}

fn candidate(i: u32, x: f32, priority: bool, dist2: f32) -> LabelCandidate {
    LabelCandidate {
        key: key(i),
        rect: Box2D::new(Point2D::new(x, 0.0), Point2D::new(x + 100.0, 18.0)),
        priority,
        dist2,
    }
}

#[test]
fn a_caption_is_cut_to_one_short_line() {
    assert_eq!(caption_text("example.test"), "example.test");
    let long = "a page title that runs well past any caption";
    let cut = caption_text(long);
    assert_eq!(cut.chars().count(), CAPTION_MAX_CHARS);
    assert!(cut.ends_with('…') && long.starts_with(cut.trim_end_matches('…')));
}

#[test]
fn overlap_drops_the_worse_caption_and_the_budget_caps_the_rest() {
    let mut candidates = vec![
        candidate(0, 0.0, true, 900.0),
        candidate(1, 50.0, false, 10.0),
        candidate(2, 200.0, false, 20.0),
        candidate(3, 400.0, false, 30.0),
    ];
    let labelled = choose_labels(&mut candidates, 40);
    assert_eq!(
        labelled,
        [key(0), key(2), key(3)]
            .into_iter()
            .collect::<std::collections::HashSet<_>>()
    );
    let labelled = choose_labels(&mut candidates, 2);
    assert_eq!(
        labelled,
        [key(0), key(2)]
            .into_iter()
            .collect::<std::collections::HashSet<_>>()
    );
}

fn grid(count: usize, spacing: f32) -> (Canvas, Vec<NodeKey>) {
    let mut graph = Graph::new();
    let at = |i: usize| PortablePoint::new((i % 6) as f32 * spacing, (i / 6) as f32 * spacing);
    let keys: Vec<NodeKey> = (0..count)
        .map(|i| apply::add_node(&mut graph, None, format!("mere://n/{i}"), at(i)))
        .collect();
    let mut canvas = Canvas::with_graph(graph);
    canvas.resize(1000, 800);
    canvas.reseed();
    canvas.node_tier.forced = true;
    canvas.set_physics_paused(true);
    let placed: Vec<_> = keys
        .iter()
        .enumerate()
        .map(|(i, key)| (*key, at(i)))
        .collect();
    canvas.land_paused_positions(&placed);
    (canvas, keys)
}

fn shown(canvas: &Canvas) -> Vec<bool> {
    canvas
        .node_tier
        .assigner
        .holders()
        .map(|(_, slot)| {
            canvas
                .node_document
                .rendered_visible(canvas.node_tier.dom[slot].caption)
        })
        .collect()
}

#[test]
fn sparse_nodes_are_all_labelled_under_their_bodies() {
    let (mut canvas, _) = grid(12, 220.0);
    canvas.fit_visible();
    canvas.frame(1000, 800);
    canvas.frame(1000, 800);
    let shown = shown(&canvas);
    assert_eq!(shown.len(), 12);
    assert!(shown.iter().all(|shown| *shown), "{shown:?}");
    let (_, slot) = canvas.node_tier.assigner.holders().next().unwrap();
    let element = &canvas.node_tier.dom[slot];
    let body = canvas.node_document.fragment_rect(element.gnode).unwrap();
    let caption = canvas.node_document.fragment_rect(element.caption).unwrap();
    let centre = |rect: [f32; 4]| rect[0] + rect[2] * 0.5;
    assert!(
        (centre(caption) - centre(body)).abs() < 1.0,
        "{body:?} {caption:?}"
    );
    assert!(
        (caption[1] - (body[1] + body[3] + 2.0)).abs() < 1.0,
        "{body:?} {caption:?}"
    );
}

#[test]
fn crowded_nodes_keep_one_caption_where_they_would_overlap() {
    let (mut canvas, keys) = grid(12, 4.0);
    canvas.fit_visible();
    canvas.select_only(keys[11]);
    canvas.frame(1000, 800);
    canvas.frame(1000, 800);
    let shown = shown(&canvas);
    assert!(shown.iter().any(|shown| *shown));
    assert!(shown.iter().any(|shown| !*shown), "{shown:?}");
    let slot = canvas.node_tier.assigner.slot(keys[11]).unwrap();
    assert!(
        canvas
            .node_document
            .rendered_visible(canvas.node_tier.dom[slot].caption),
        "the selected node keeps its caption"
    );
}

#[test]
fn the_budget_bounds_how_many_captions_show() {
    let (mut canvas, _) = grid(12, 220.0);
    canvas.set_label_budget(5);
    canvas.fit_visible();
    canvas.frame(1000, 800);
    canvas.frame(1000, 800);
    assert_eq!(shown(&canvas).iter().filter(|shown| **shown).count(), 5);
}

#[test]
fn grammar_labels_at_rest_caption_every_site() {
    let (mut canvas, _) = grid(12, 220.0);
    canvas.set_graph_grammar(true);
    canvas.set_grammar_labels_at_rest(true);
    canvas.fit_visible();
    canvas.frame(1000, 800);
    canvas.frame(1000, 800);
    let shown = shown(&canvas);
    eprintln!("zoom {} shown {shown:?}", canvas.camera.zoom);
    for (_, slot) in canvas.node_tier.assigner.holders().take(2) {
        let element = &canvas.node_tier.dom[slot];
        eprintln!(
            "body {:?} caption {:?}",
            canvas.node_document.fragment_rect(element.gnode),
            canvas.node_document.fragment_rect(element.caption)
        );
    }
    assert!(shown.iter().all(|shown| *shown), "{shown:?}");
}

#[test]
fn grammar_labels_at_rest_without_the_tier() {
    let (mut canvas, keys) = grid(12, 220.0);
    canvas.node_tier.forced = false;
    canvas.set_graph_grammar(true);
    canvas.set_grammar_labels_at_rest(true);
    canvas.fit_visible();
    canvas.frame(1000, 800);
    canvas.frame(1000, 800);
    let mut shown = Vec::new();
    for key in &keys {
        let gnode = canvas.gnode_of[key];
        let caption = canvas
            .node_document
            .dom()
            .dom_children(gnode)
            .next()
            .unwrap();
        let class = canvas.node_document.dom().attribute(
            gnode,
            &layout_dom_api::Namespace::from(""),
            &layout_dom_api::LocalName::from("class"),
        );
        eprintln!(
            "class {class:?} caption {:?}",
            canvas.node_document.fragment_rect(caption)
        );
        shown.push(canvas.node_document.rendered_visible(caption));
    }
    assert!(shown.iter().all(|shown| *shown), "{shown:?}");
}

#[test]
fn zoomed_out_captions_counter_scale_to_a_readable_size() {
    assert_eq!(caption_scale(0.3, None), 1.0);
    assert_eq!(caption_scale(1.0, Some(12.0)), 1.0);
    assert_eq!(caption_scale(0.3, Some(12.0)), 2.85);
    assert_eq!(caption_scale(0.01, Some(12.0)), 4.0);
    let (mut canvas, keys) = grid(12, 220.0);
    canvas.node_tier.forced = false;
    canvas.set_graph_grammar(true);
    canvas.set_grammar_labels_at_rest(true);
    canvas.set_caption_min_px(Some(12.0));
    canvas.fit_visible();
    let offset = canvas.camera().offset;
    canvas.set_camera(crate::canvas::CameraView { offset, zoom: 0.3 });
    canvas.frame(1000, 800);
    let gnode = canvas.gnode_of[&keys[0]];
    let caption = canvas
        .node_document
        .dom()
        .dom_children(gnode)
        .next()
        .unwrap();
    let style = canvas
        .node_document
        .dom()
        .attribute(
            caption,
            &layout_dom_api::Namespace::from(""),
            &layout_dom_api::LocalName::from("style"),
        )
        .map(str::to_string);
    assert_eq!(
        style.as_deref(),
        Some("transform: scale(2.85); transform-origin: 50% 0;")
    );
}

#[test]
fn hiding_a_label_that_now_overlaps_keeps_the_layout() {
    for forced in [true, false] {
        let (mut canvas, keys) = grid(12, 220.0);
        canvas.node_tier.forced = forced;
        canvas.fit_visible();
        canvas.frame(1000, 800);
        canvas.frame(1000, 800);
        let layout = canvas.node_document.layout_generation();
        let visible = |canvas: &Canvas| {
            let dom = canvas.node_document.dom();
            let captions = keys.iter().map(|key| {
                let gnode = match canvas.node_tier.assigner.slot(*key) {
                    Some(slot) if forced => canvas.node_tier.dom[slot].gnode,
                    _ => canvas.gnode_of[key],
                };
                dom.dom_children(gnode).next().unwrap()
            });
            captions
                .filter(|caption| canvas.node_document.rendered_visible(*caption))
                .count()
        };
        let before = visible(&canvas);
        canvas.land_paused_positions(&[(keys[1], PortablePoint::new(4.0, 0.0))]);
        canvas.frame(1000, 800);
        assert!(visible(&canvas) < before, "forced {forced}");
        assert_eq!(
            canvas.node_document.layout_generation(),
            layout,
            "forced {forced}"
        );
    }
}

#[test]
fn captions_counter_scale_through_a_zoom_without_laying_out_again() {
    for forced in [true, false] {
        let (mut canvas, _) = grid(12, 220.0);
        canvas.node_tier.forced = forced;
        canvas.set_caption_min_px(Some(12.0));
        canvas.fit_visible();
        canvas.frame(1000, 800);
        canvas.frame(1000, 800);
        let layout = canvas.node_document.layout_generation();
        let offset = canvas.camera().offset;
        for zoom in [0.9, 0.8, 0.6, 0.45, 0.6, 1.0] {
            canvas.set_camera(crate::canvas::CameraView { offset, zoom });
            canvas.frame(1000, 800);
            assert_eq!(
                canvas.node_document.layout_generation(),
                layout,
                "forced {forced} zoom {zoom}"
            );
        }
        assert_eq!(canvas.caption_scale, 1.0);
    }
}
