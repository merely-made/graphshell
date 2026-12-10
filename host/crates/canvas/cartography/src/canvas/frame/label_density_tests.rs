// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::*;

fn node(key: u32, x: f32, y: f32, priority: LabelPriority) -> LabelCandidate<u32> {
    LabelCandidate {
        key,
        body: LabelRect::new(x, y, x + 36.0, y + 36.0),
        priority,
        text: Some(format!("node {key}")),
        scale: 1.0,
    }
}

fn grid(count: u32) -> Vec<LabelCandidate<u32>> {
    (0..count)
        .map(|i| node(i, (i % 5) as f32 * 150.0, (i / 5) as f32 * 120.0, LabelPriority::Other))
        .collect()
}

fn kept(plan: &Option<Vec<PlacedLabel<u32>>>) -> Vec<u32> {
    let mut keys: Vec<u32> = plan.as_ref().expect("plan applies").iter().map(|p| p.key).collect();
    keys.sort();
    keys
}

#[test]
fn fifteen_well_spaced_nodes_all_get_labels() {
    let plan = plan_labels(&grid(15), DEFAULT_LABEL_LIMIT, &estimate_width);
    assert_eq!(kept(&plan), (0..15).collect::<Vec<_>>());
}

#[test]
fn a_label_sits_under_its_node_and_is_one_line_wide_at_most() {
    let mut nodes = vec![node(1, 100.0, 100.0, LabelPriority::Other)];
    nodes[0].text = Some("a title far longer than the label can ever be".into());
    let placed = plan_labels(&nodes, 40, &estimate_width).unwrap();
    let rect = placed[0].rect;
    assert_eq!(rect.min_y, 136.0 + LABEL_GAP_PX);
    assert_eq!(rect.max_y - rect.min_y, LABEL_LINE_HEIGHT_PX);
    assert_eq!(rect.max_x - rect.min_x, LABEL_MAX_WIDTH_PX);
    assert_eq!(0.5 * (rect.min_x + rect.max_x), 118.0, "centred under the body");
}

#[test]
fn two_overlapping_nodes_keep_the_higher_priority_label_only() {
    // Same row, 10px apart: each label box runs under the other's.
    let nodes = vec![
        node(1, 100.0, 100.0, LabelPriority::Other),
        node(2, 110.0, 100.0, LabelPriority::Selected),
    ];
    assert_eq!(kept(&plan_labels(&nodes, 40, &estimate_width)), vec![2]);
}

#[test]
fn the_focused_node_wins_a_collision() {
    let nodes = vec![
        node(1, 100.0, 100.0, LabelPriority::Selected),
        node(2, 110.0, 100.0, LabelPriority::Focused),
        node(3, 105.0, 100.0, LabelPriority::Other),
    ];
    assert_eq!(kept(&plan_labels(&nodes, 40, &estimate_width)), vec![2]);
}

#[test]
fn a_label_is_dropped_when_it_would_cover_another_nodes_body() {
    // Node 2 sits where node 1's label would be drawn.
    let nodes = vec![
        node(1, 100.0, 100.0, LabelPriority::Focused),
        node(2, 100.0, 142.0, LabelPriority::Other),
    ];
    assert_eq!(kept(&plan_labels(&nodes, 40, &estimate_width)), vec![2]);
}

#[test]
fn a_node_without_text_blocks_but_draws_nothing() {
    let mut nodes = vec![node(1, 100.0, 100.0, LabelPriority::Other), node(2, 100.0, 142.0, LabelPriority::Other)];
    nodes[1].text = None;
    assert_eq!(kept(&plan_labels(&nodes, 40, &estimate_width)), Vec::<u32>::new());
}

#[test]
fn more_nodes_than_the_limit_fall_back_to_todays_rule() {
    assert!(plan_labels(&grid(41), 40, &estimate_width).is_none());
    assert!(plan_labels(&grid(40), 40, &estimate_width).is_some(), "the limit itself still labels");
}

#[test]
fn limit_zero_never_labels_all() {
    assert!(plan_labels(&grid(3), 0, &estimate_width).is_none());
    assert!(plan_labels::<u32>(&[], 0, &estimate_width).is_none());
}

#[test]
fn the_answer_does_not_depend_on_listing_order() {
    let mut nodes = grid(12);
    nodes.push(node(100, 20.0, 0.0, LabelPriority::Other)); // collides with node 0
    nodes.push(node(101, 30.0, 0.0, LabelPriority::Selected));
    let forward = plan_labels(&nodes, 40, &estimate_width).unwrap();
    nodes.reverse();
    let reversed = plan_labels(&nodes, 40, &estimate_width).unwrap();
    nodes.rotate_left(5);
    let rotated = plan_labels(&nodes, 40, &estimate_width).unwrap();
    assert_eq!(forward, reversed);
    assert_eq!(forward, rotated);
}

#[test]
fn zoom_scales_the_label_box() {
    let mut nodes = vec![node(1, 0.0, 0.0, LabelPriority::Other)];
    nodes[0].scale = 2.0;
    nodes[0].body = LabelRect::new(0.0, 0.0, 72.0, 72.0);
    let rect = plan_labels(&nodes, 40, &estimate_width).unwrap()[0].rect;
    assert_eq!(rect.max_y - rect.min_y, 2.0 * LABEL_LINE_HEIGHT_PX);
    assert_eq!(rect.min_y, 72.0 + 2.0 * LABEL_GAP_PX);
}