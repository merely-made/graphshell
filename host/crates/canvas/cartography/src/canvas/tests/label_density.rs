// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Density-adaptive labels through a frame: the class each gnode carries.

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

fn under(canvas: &Canvas, key: NodeKey) -> bool {
    class_of(canvas, key).contains("gnode-label-under")
}

#[test]
fn a_fifteen_node_map_labels_every_non_overlapping_node() {
    let (mut canvas, keys) = row(15, 130.0);
    canvas.frame(1200, 800);
    for key in keys {
        let class = class_of(&canvas, key);
        assert!(class.contains("gnode-label-under"), "{class}");
        assert!(!class.contains("gnode-quiet"), "{class}");
    }
}

#[test]
fn the_default_limit_is_forty_and_the_host_can_change_it() {
    let (mut canvas, _) = row(1, 130.0);
    assert_eq!(canvas.label_limit(), Canvas::DEFAULT_LABEL_LIMIT);
    assert_eq!(canvas.label_limit(), 40);
    canvas.set_label_limit(7);
    assert_eq!(canvas.label_limit(), 7);
}

#[test]
fn more_nodes_in_view_than_the_limit_keep_the_grammar_rule() {
    let (mut canvas, keys) = row(15, 130.0);
    canvas.set_label_limit(14);
    canvas.frame(1200, 800);
    for key in keys {
        let class = class_of(&canvas, key);
        assert!(class.contains("gnode-quiet") && !class.contains("gnode-label-under"), "{class}");
    }
}

#[test]
fn limit_zero_never_labels_all() {
    let (mut canvas, keys) = row(3, 130.0);
    canvas.set_label_limit(0);
    canvas.frame(1200, 800);
    assert!(keys.iter().all(|&key| !under(&canvas, key)));
}

#[test]
fn without_the_grammar_the_caption_stays_beside_the_tile() {
    let (mut canvas, keys) = row(3, 130.0);
    canvas.set_graph_grammar(false);
    canvas.frame(1200, 800);
    assert!(keys.iter().all(|&key| !under(&canvas, key)));
}

#[test]
fn on_a_collision_the_selected_node_keeps_its_label() {
    // 10px apart: the labels meet, and the selected node outranks its neighbour.
    let (mut canvas, keys) = row(2, 10.0);
    let selected = canvas.graph().get_node(keys[1]).unwrap().id;
    canvas.select_member(selected);
    canvas.frame(1200, 800);
    assert!(under(&canvas, keys[1]), "the focused node is labelled");
    assert!(!under(&canvas, keys[0]), "the colliding label is dropped");
    assert!(
        class_of(&canvas, keys[0]).contains("gnode-quiet"),
        "a dropped label falls back to the grammar's rule"
    );
}