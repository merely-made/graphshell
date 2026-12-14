// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Captions under the graph grammar, through a frame: the class each gnode
//! carries (`frame/labels.rs`).

use super::*;

fn class_of(canvas: &Canvas, key: NodeKey) -> String {
    canvas
        .node_document
        .dom()
        .attribute(canvas.gnode_of[&key], &Namespace::from(""), &LocalName::from("class"))
        .unwrap()
        .to_owned()
}

/// `count` pages on a grid `spacing` px apart (8 a row), paused, grammar on.
fn row(count: usize, spacing: f32) -> (Canvas, Vec<NodeKey>) {
    let mut graph = Graph::new();
    let keys: Vec<NodeKey> = (0..count)
        .map(|i| graph.add_node(format!("https://site{i}.example/page"), PortablePoint::zero()))
        .collect();
    let mut canvas = Canvas::with_graph(graph);
    canvas.resize(1200, 800);
    for (i, key) in keys.iter().enumerate() {
        let at = PortablePoint::new(100.0 + (i % 8) as f32 * spacing, 100.0 + (i / 8) as f32 * 120.0);
        canvas.view.set_position(*key, at);
    }
    canvas.set_physics_paused(true);
    canvas.set_graph_grammar(true);
    canvas.cursor_moved(-10_000.0, -10_000.0);
    (canvas, keys)
}

fn hidden(canvas: &Canvas, key: NodeKey) -> bool {
    class_of(canvas, key).contains("gnode-unlabelled")
}

#[test]
fn few_nodes_in_view_are_all_labelled_whatever_the_grammar_labels() {
    let (mut canvas, keys) = row(5, 200.0);
    canvas.frame(1200, 800);
    for key in keys {
        let class = class_of(&canvas, key);
        assert!(!class.contains("gnode-quiet") && !class.contains("gnode-unlabelled"), "{class}");
    }
}

#[test]
fn the_default_budget_is_forty_and_the_host_can_change_it() {
    let (mut canvas, _) = row(1, 200.0);
    assert_eq!(canvas.label_budget(), Canvas::DEFAULT_LABEL_BUDGET);
    assert_eq!(canvas.label_budget(), 40);
    canvas.set_label_budget(7);
    assert_eq!(canvas.label_budget(), 7);
}

#[test]
fn labelling_every_node_when_few_is_on_by_default() {
    let (mut canvas, _) = row(1, 200.0);
    assert!(canvas.labels_all_when_few());
    canvas.set_labels_all_when_few(false);
    assert!(!canvas.labels_all_when_few());
}

#[test]
fn switched_off_at_or_under_the_budget_only_the_grammar_labels() {
    let (mut canvas, keys) = row(5, 200.0);
    canvas.set_labels_all_when_few(false);
    canvas.frame(1200, 800);
    for key in keys {
        let class = class_of(&canvas, key);
        assert!(class.contains("gnode-quiet") && class.contains("gnode-unlabelled"), "{class}");
    }
}

#[test]
fn switched_off_above_the_budget_is_unchanged() {
    let (mut canvas, keys) = row(5, 200.0);
    canvas.set_label_budget(4);
    canvas.set_labels_all_when_few(false);
    canvas.frame(1200, 800);
    for key in keys {
        assert!(hidden(&canvas, key));
    }
}

#[test]
fn budget_zero_shows_no_caption_with_the_switch_either_way() {
    for on in [true, false] {
        let (mut canvas, keys) = row(3, 200.0);
        canvas.set_label_budget(0);
        canvas.set_labels_all_when_few(on);
        canvas.frame(1200, 800);
        assert!(keys.iter().all(|&key| hidden(&canvas, key)));
    }
}

#[test]
fn more_nodes_in_view_than_the_budget_keep_the_grammar_rule() {
    let (mut canvas, keys) = row(5, 200.0);
    canvas.set_label_budget(4);
    canvas.frame(1200, 800);
    for key in keys {
        let class = class_of(&canvas, key);
        assert!(class.contains("gnode-quiet") && class.contains("gnode-unlabelled"), "{class}");
    }
}

#[test]
fn budget_zero_shows_no_caption() {
    let (mut canvas, keys) = row(3, 200.0);
    canvas.set_label_budget(0);
    canvas.frame(1200, 800);
    assert!(keys.iter().all(|&key| hidden(&canvas, key)));
}

#[test]
fn on_a_collision_the_selected_node_keeps_its_caption() {
    // 10px apart: the captions meet, and the selected node outranks its neighbour.
    let (mut canvas, keys) = row(2, 10.0);
    let selected = canvas.graph().get_node(keys[1]).unwrap().id;
    canvas.select_member(selected);
    canvas.frame(1200, 800);
    assert!(!hidden(&canvas, keys[1]), "the selected node is labelled");
    assert!(hidden(&canvas, keys[0]), "the colliding caption is hidden");
}
