// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::*;
use crate::owned_layout::FrozenDomCapture;
use genet_scripted_dom::ScriptedDom;
use layout_dom_api::{LayoutDomMut, LocalName, Namespace, QualName, ShadowRootInit};

fn name(local: &str) -> QualName {
    QualName::new(None, Namespace::from(""), LocalName::from(local))
}

fn element(dom: &mut ScriptedDom, parent: NodeId, tag: &str, css: &str) -> NodeId {
    let node = dom.create_element(name(tag));
    dom.set_attribute(node, name("style"), css);
    dom.append_child(parent, node);
    node
}

fn layout(dom: &ScriptedDom) -> OwnedLayout {
    layout_with_sheet(dom, "")
}

fn layout_with_sheet(dom: &ScriptedDom, sheet: &str) -> OwnedLayout {
    OwnedLayout::new(
        &WindowDom::document(dom),
        &[sheet],
        300.0,
        200.0,
        &[],
        &HashMap::new(),
    )
}

fn rebuild(layout: &mut OwnedLayout, dom: &mut ScriptedDom) {
    let mut mutations = Vec::new();
    dom.drain_mutations(&mut mutations);
    layout.rebuild(&WindowDom::document(dom), 300.0, 200.0, &mutations, true);
}

fn table_row(dom: &mut ScriptedDom, strip: NodeId, index: usize, before: Option<NodeId>) -> NodeId {
    let row = dom.create_element(name("div"));
    dom.set_attribute(row, name("class"), "table-row");
    dom.set_attribute(
        row,
        name("style"),
        &format!(
            "position:absolute;left:0;top:{}px;width:240px;height:12px",
            index * 12
        ),
    );
    for column in 0..2 {
        let cell = element(
            dom,
            row,
            "div",
            "width:120px;height:6px;font-size:6px;line-height:6px",
        );
        let text = dom.create_text(&format!("row {index} cell {column}"));
        dom.append_child(cell, text);
    }
    dom.insert_before(strip, row, before);
    row
}

fn one_row_snapshot(window: usize) -> (usize, usize) {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let initial_style = "position:absolute;top:0;left:0;width:240px;height:160px";
    let shifted_style = "position:absolute;top:-12px;left:0;width:240px;height:160px";
    let strip = element(&mut dom, root, "div", initial_style);
    let rows: Vec<_> = (0..window)
        .map(|index| table_row(&mut dom, strip, index, None))
        .collect();
    let (leaving, first_kept, last_kept) = (rows[0], rows[1], rows[window - 1]);
    dom.drain_mutations(&mut Vec::new());
    let mut layout = layout(&dom);
    let mut capture = FrozenDomCapture::default();
    let (displayed, initial) = capture.capture(&WindowDom::document(&dom));
    assert!(initial.full_capture);
    assert_eq!(initial.copied_nodes, 2 + 5 * window);

    dom.set_attribute(strip, name("style"), shifted_style);
    dom.remove(leaving);
    let entering = table_row(&mut dom, strip, window, None);
    let mut mutations = Vec::new();
    dom.drain_mutations(&mut mutations);
    let view = WindowDom::document(&dom);
    assert!(layout.rebuild(&view, 300.0, 200.0, &mutations, true));
    capture.record_mutations(&view, mutations);
    let (prepared, changed) = capture.capture(&view);
    assert!(!changed.full_capture);

    let style = |dom: &FrozenDom| {
        dom.attribute(strip, &Namespace::from(""), &LocalName::from("style"))
            .map(str::to_owned)
    };
    assert_eq!(style(&displayed).as_deref(), Some(initial_style));
    assert_eq!(displayed.dom_children(strip).next(), Some(leaving));
    assert_eq!(displayed.prev_sibling(first_kept), Some(leaving));
    assert_eq!(displayed.next_sibling(last_kept), None);
    assert!(!displayed.is_live(entering));
    assert_eq!(style(&prepared).as_deref(), Some(shifted_style));
    assert_eq!(prepared.dom_children(strip).last(), Some(entering));
    assert_eq!(prepared.prev_sibling(first_kept), None);
    assert_eq!(prepared.next_sibling(last_kept), Some(entering));
    assert!(!prepared.is_live(leaving));

    let (_, idle) = capture.capture(&view);
    assert!(!idle.full_capture);
    assert_eq!((idle.copied_nodes, idle.removed_nodes), (0, 0));
    (changed.copied_nodes, changed.removed_nodes)
}

#[test]
fn d81_one_retained_row_shift_bounds_frozen_dom_work_as_the_window_grows() {
    const NODES_PER_ROW: usize = 5;
    let samples = [4, 8, 12].map(|window| (window, one_row_snapshot(window)));
    eprintln!("(visible rows, (copied nodes, removed nodes)): {samples:?}");
    for (window, (copied, removed)) in samples {
        // The inserted subtree, the strip, and its two changed adjacency
        // boundaries. The kept rows' descendants did not change.
        assert!(
            (NODES_PER_ROW..=NODES_PER_ROW + 3).contains(&copied),
            "{window} rows copied {copied} nodes"
        );
        assert_eq!((copied, removed), samples[0].1);
        assert_eq!(removed, NODES_PER_ROW);
    }
}

const ROW_SHEET: &str = ".table-row:nth-child(odd) { background-color: #eee; }";

fn row_window(window: usize) -> (ScriptedDom, NodeId, Vec<NodeId>, OwnedLayout) {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    // A stable branch outside the shifting strip lets structural selector
    // invalidation remain local, as it does with the table's header.
    element(
        &mut dom,
        root,
        "div",
        "position:absolute;top:175px;left:0;width:240px;height:18px",
    );
    let strip = element(
        &mut dom,
        root,
        "div",
        "position:absolute;top:0;left:0;width:240px;height:160px",
    );
    let rows = (0..window)
        .map(|index| table_row(&mut dom, strip, index, None))
        .collect();
    dom.drain_mutations(&mut Vec::new());
    let layout = layout_with_sheet(&dom, ROW_SHEET);
    (dom, strip, rows, layout)
}

fn shift_one_row(
    layout: &mut OwnedLayout,
    dom: &mut ScriptedDom,
    strip: NodeId,
    rows: &mut Vec<NodeId>,
    previous_first: usize,
    first: usize,
) {
    assert_eq!(first.abs_diff(previous_first), 1);
    let style = format!(
        "position:absolute;top:-{}px;left:0;width:240px;height:160px",
        first * 12
    );
    dom.set_attribute(strip, name("style"), &style);
    if first > previous_first {
        dom.remove(rows.remove(0));
        rows.push(table_row(dom, strip, first + rows.len(), None));
    } else {
        dom.remove(rows.pop().unwrap());
        let entering = table_row(dom, strip, first, Some(rows[0]));
        rows.insert(0, entering);
    }
    let mut mutations = Vec::new();
    dom.drain_mutations(&mut mutations);
    assert!(
        layout.rebuild(&WindowDom::document(dom), 300.0, 200.0, &mutations, true),
        "{} visible rows after shift {previous_first} to {first}: {:?}; {:?}",
        rows.len(),
        layout.borrowed_work,
        layout.style.last_stats()
    );
    assert_eq!(
        layout.borrowed_work.route,
        genet_livery::BorrowedLayoutRoute::ScrollBatch
    );
    assert_eq!(
        (
            layout.borrowed_work.entering_roots,
            layout.borrowed_work.leaving_roots
        ),
        (1, 1)
    );
}

#[test]
fn d81_consecutive_retained_row_shifts_recycle_input_planes() {
    let mut one_row_format_count = None;
    for window in [4, 8, 12] {
        let (mut dom, strip, mut rows, mut layout) = row_window(window);
        let mut displayed = layout.presented_input(&WindowDom::document(&dom));
        assert!(layout.take_input_full_plane_copies() > 0, "cold capture");

        for (previous_first, first) in [(0, 1), (1, 2), (2, 3), (3, 2), (2, 1), (1, 0)] {
            let old_hit = rows[1];
            let old_caret = displayed.caret_position(old_hit, 8.0, 15.0);
            let old_style = displayed.styles.get(old_hit).cloned();
            assert!(old_caret.is_some(), "the displayed row has shaped text");
            shift_one_row(
                &mut layout,
                &mut dom,
                strip,
                &mut rows,
                previous_first,
                first,
            );
            let formatted = layout.borrowed_work.formatted_fragments;
            assert!(formatted > 0, "the live layout formatted the entering row");
            assert_eq!(formatted, *one_row_format_count.get_or_insert(formatted));
            let view = WindowDom::document(&dom);
            let prepared = layout.presented_input(&view);

            assert!(view.contains(old_hit) && view.contains(rows[1]));
            assert_eq!(displayed.hit_at(220.0, 18.0), Some(old_hit));
            assert_eq!(displayed.caret_position(old_hit, 8.0, 15.0), old_caret);
            assert_eq!(displayed.styles.get(old_hit), old_style.as_ref());
            assert_ne!(
                prepared.styles.get(old_hit),
                old_style.as_ref(),
                "row parity changed"
            );

            let fresh = layout_with_sheet(&dom, ROW_SHEET).presented_input(&view);
            for (position, &row) in rows.iter().enumerate() {
                let y = position as f32 * 12.0 + 3.0;
                assert_eq!(prepared.hit_at(220.0, y), Some(row));
                assert_eq!(prepared.hit_at(220.0, y), fresh.hit_at(220.0, y));
                let local = fresh.local_in(row, (220.0, y));
                assert!(local.is_some());
                assert_eq!(prepared.local_in(row, (220.0, y)), local);
                let caret = fresh.caret_position(row, 8.0, y);
                assert!(
                    caret.is_some(),
                    "fresh layout has a text caret in row {position}"
                );
                assert_eq!(prepared.caret_position(row, 8.0, y), caret);
                assert_eq!(prepared.styles.get(row), fresh.styles.get(row));
            }
            let retired = std::mem::replace(&mut displayed, prepared);
            assert!(
                layout.recycle_input_planes(&view, retired),
                "the retired pair applied the live layout's committed result"
            );
            assert_eq!(
                layout.take_input_full_plane_copies(),
                0,
                "{window} visible rows after shift {first}"
            );
        }
    }
}

#[test]
fn skipped_presentation_rejects_stale_input_planes_then_recovers() {
    let (mut dom, strip, mut rows, mut layout) = row_window(4);
    let stale = layout.presented_input(&WindowDom::document(&dom));
    assert!(layout.take_input_full_plane_copies() > 0);
    shift_one_row(&mut layout, &mut dom, strip, &mut rows, 0, 1);
    // The next layout supersedes the first shift before it is presented.
    shift_one_row(&mut layout, &mut dom, strip, &mut rows, 1, 2);
    let view = WindowDom::document(&dom);
    let displayed = layout.presented_input(&view);
    assert!(!layout.recycle_input_planes(&view, stale));
    let old_hit = rows[1];
    assert_eq!(layout.take_input_full_plane_copies(), 0);

    shift_one_row(&mut layout, &mut dom, strip, &mut rows, 2, 3);
    assert_eq!(layout.take_input_full_plane_copies(), 1);
    let view = WindowDom::document(&dom);
    let prepared = layout.presented_input(&view);
    let fresh = layout_with_sheet(&dom, ROW_SHEET).presented_input(&view);
    assert_eq!(displayed.hit_at(220.0, 18.0), Some(old_hit));
    assert_eq!(prepared.hit_at(220.0, 18.0), Some(rows[1]));
    assert_eq!(fresh.hit_at(220.0, 18.0), Some(rows[1]));
    assert!(layout.recycle_input_planes(&view, displayed));
}

#[test]
fn semantic_stamp_expires_on_scroll_dom_mutation_or_layout_replacement() {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let node = element(&mut dom, root, "div", "");
    let mut current = layout(&dom);
    let view = WindowDom::document(&dom);
    let stamp = current.semantic_stamp(&view);
    assert!(stamp.matches(&current, &view));
    assert!(!stamp.matches(&layout(&dom), &view));
    current.viewport_scroll = (0.0, 8.0);
    assert!(!stamp.matches(&current, &view));
    current.viewport_scroll = (0.0, 0.0);
    dom.set_attribute(node, name("aria-label"), "changed");
    assert!(!stamp.matches(&current, &WindowDom::document(&dom)));
    dom.drain_mutations(&mut Vec::new());
    assert!(!stamp.matches(&current, &WindowDom::document(&dom)));
}

#[test]
fn pending_reorder_and_removal_keep_the_displayed_hit_identity() {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let css = "position:absolute;left:10px;top:10px;width:80px;height:40px;";
    let first = element(&mut dom, root, "div", css);
    let second = element(&mut dom, root, "div", css);
    let mut layout = layout(&dom);
    let displayed = layout.presented_input(&WindowDom::document(&dom));
    assert_eq!(displayed.hit_at(20.0, 20.0), Some(second));
    dom.move_before(root, first, None);
    rebuild(&mut layout, &mut dom);
    assert_eq!(
        layout.hit_test(&WindowDom::document(&dom), 20.0, 20.0),
        Some(first)
    );
    assert_eq!(displayed.hit_at(20.0, 20.0), Some(second));
    assert!(!displayed.matches_dom(&WindowDom::document(&dom)));
    assert!(layout.generation > displayed.layout_generation());
    dom.remove(second);
    assert!(!WindowDom::document(&dom).contains(second));
    assert_eq!(displayed.hit_at(20.0, 20.0), Some(second));
    assert!(displayed.local_in(second, (20.0, 20.0)).is_some());
}

struct NeverDraw;
impl crate::producer::TextureProducer for NeverDraw {
    fn render(
        &mut self,
        _: &crate::producer::ProducerContext<'_>,
    ) -> Option<crate::producer::ProducedTexture> {
        panic!("input snapshot tests do not render")
    }
}

#[test]
fn transformed_producer_content_admission_uses_displayed_geometry() {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let leaf = element(
        &mut dom,
        root,
        "custom-leaf",
        "position:absolute;left:20px;top:10px;width:40px;height:30px;border:4px solid black;padding:6px;transform:scale(2);transform-origin:0 0;",
    );
    dom.set_attribute(leaf, name("key"), "7");
    let mut registry = ProducerRegistry::new();
    registry.register(7, NeverDraw, &[]).unwrap();
    let mut layout = layout(&dom);
    let view = WindowDom::document(&dom);
    let displayed = layout.presented_input(&view);
    let point = (50.0, 40.0);
    let local = layout.local_coordinates(&view, leaf, point).unwrap();
    assert_eq!(displayed.local_in(leaf, point), Some(local));
    assert!(displayed.admits_producer_pointer(leaf, point, &registry));
    assert!(!displayed.admits_producer_pointer(leaf, (21.0, 11.0), &registry));
    assert_eq!(displayed.hit_at(point.0, point.1), Some(leaf));
    dom.set_attribute(
        leaf,
        name("style"),
        "position:absolute;left:180px;top:100px;width:40px;height:30px;transform:scale(.5);",
    );
    rebuild(&mut layout, &mut dom);
    assert_ne!(
        layout.hit_test(&WindowDom::document(&dom), point.0, point.1),
        Some(leaf)
    );
    assert_eq!(displayed.local_in(leaf, point), Some(local));
    assert!(displayed.admits_producer_pointer(leaf, point, &registry));
}

#[test]
fn element_and_document_scroll_changes_do_not_move_the_displayed_plane() {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let scroller = element(
        &mut dom,
        root,
        "div",
        "width:100px;height:70px;overflow:auto;",
    );
    let first = element(&mut dom, scroller, "div", "width:100px;height:100px;");
    let second = element(&mut dom, scroller, "div", "width:100px;height:100px;");
    element(&mut dom, root, "div", "height:600px;");
    let mut layout = layout(&dom);
    let view = WindowDom::document(&dom);
    layout.set_element_scroll(&view, HashMap::from([(scroller, (0.0, 20.0))]));
    layout.set_viewport_scroll((0.0, 10.0));
    let displayed = layout.presented_input(&view);
    let before = layout.local_coordinates(&view, first, (10.0, 10.0));
    assert_eq!(displayed.hit_at(10.0, 10.0), Some(first));
    assert_eq!(displayed.local_in(first, (10.0, 10.0)), before);
    assert_eq!(
        displayed.hit_at(10.0, 90.0),
        layout.hit_test(&view, 10.0, 90.0),
        "ancestor clip stays with Genet"
    );
    layout.set_element_scroll(&view, HashMap::from([(scroller, (0.0, 120.0))]));
    layout.set_viewport_scroll((0.0, 20.0));
    assert_eq!(layout.hit_test(&view, 10.0, 10.0), Some(second));
    assert_eq!(displayed.hit_at(10.0, 10.0), Some(first));
    assert_eq!(displayed.local_in(first, (10.0, 10.0)), before);
    assert!(
        displayed.matches_dom(&view),
        "scroll has no text/DOM mutation"
    );
}

#[test]
fn frozen_dom_retains_scoped_light_shadow_slot_attribute_and_text_facts() {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let window = element(&mut dom, root, "div", "width:100px;");
    let outside = element(&mut dom, root, "div", "height:20px;");
    let host = element(&mut dom, window, "div", "");
    let light = element(&mut dom, host, "span", "");
    let text = dom.create_text("displayed text");
    dom.append_child(light, text);
    let unslotted = element(&mut dom, host, "span", "");
    dom.set_attribute(unslotted, name("slot"), "missing");
    let shadow = dom.attach_shadow_unchecked(host, ShadowRootInit::default(), false);
    let slot = element(&mut dom, shadow, "slot", "");
    let fallback = element(&mut dom, slot, "i", "");
    let view = WindowDom::new(&dom, window);
    let frozen = FrozenDom::capture(&view);
    assert_eq!(frozen.document(), window);
    assert_eq!(frozen.parent(window), None);
    assert!(frozen.element_name(window).is_none());
    assert!(!frozen.is_live(outside));
    assert!(frozen.is_live(unslotted) && frozen.is_live(fallback));
    assert_eq!(
        frozen.dom_children(host).collect::<Vec<_>>(),
        vec![light, unslotted]
    );
    assert_eq!(frozen.flat_children(host).collect::<Vec<_>>(), vec![slot]);
    assert_eq!(frozen.flat_children(slot).collect::<Vec<_>>(), vec![light]);
    assert_eq!(frozen.assigned_slot(light), Some(slot));
    assert_eq!(frozen.assigned_nodes(slot), vec![light]);
    assert_eq!(frozen.shadow_roots(), vec![shadow]);
    assert_eq!(frozen.shadow_host(shadow), Some(host));
    assert_eq!(frozen.shadow_root(host), Some(shadow));
    assert_eq!(frozen.shadow_init(host), dom.shadow_init(host));
    dom.set_text(text, "pending replacement");
    dom.set_attribute(unslotted, name("slot"), "");
    dom.remove(host);
    assert_eq!(frozen.text(text), Some("displayed text"));
    assert_eq!(
        frozen.attribute(unslotted, &Namespace::from(""), &LocalName::from("slot")),
        Some("missing")
    );
    assert_eq!(frozen.flat_children(slot).collect::<Vec<_>>(), vec![light]);
}

#[test]
fn matching_rejects_fresh_documents_roots_and_mutations_but_not_log_drains() {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let child = element(&mut dom, root, "div", "height:20px;");
    let layout = layout(&dom);
    let displayed = layout.presented_input(&WindowDom::document(&dom));
    let sequence = displayed.dom_sequence();
    assert!(displayed.matches_dom(&WindowDom::document(&dom)));
    dom.drain_mutations(&mut Vec::new());
    assert!(displayed.matches_dom(&WindowDom::document(&dom)));
    assert_eq!(dom_sequence(&WindowDom::document(&dom)), sequence);
    assert!(!displayed.matches_dom(&WindowDom::new(&dom, child)));
    let fresh = ScriptedDom::new();
    assert!(!displayed.matches_dom(&WindowDom::document(&fresh)));
    dom.set_attribute(child, name("title"), "new");
    assert!(!displayed.matches_dom(&WindowDom::document(&dom)));
    let foreign = fresh.document();
    assert!(displayed.local_in(foreign, (0.0, 0.0)).is_none());
    assert!(!displayed.admits_producer_pointer(foreign, (0.0, 0.0), &ProducerRegistry::new()));
}

#[test]
fn caret_uses_retained_text_frames_after_the_live_text_changes() {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let field = element(
        &mut dom,
        root,
        "div",
        "width:200px;height:40px;font-size:16px;line-height:24px;",
    );
    let text = dom.create_text("displayed words");
    dom.append_child(field, text);
    let mut layout = layout(&dom);
    let view = WindowDom::document(&dom);
    let displayed = layout.presented_input(&view);
    let expected = layout.caret_position_at_point(&view, field, 30.0, 10.0);
    assert!(
        expected.is_some(),
        "the fixture must retain an actual text frame"
    );
    assert_eq!(displayed.caret_position(field, 30.0, 10.0), expected);
    dom.set_text(text, "");
    rebuild(&mut layout, &mut dom);
    assert!(!displayed.matches_dom(&WindowDom::document(&dom)));
    assert_eq!(displayed.caret_position(field, 30.0, 10.0), expected);
    assert!(
        layout
            .caret_position_at_point(&WindowDom::document(&dom), field, 30.0, 10.0)
            .is_none()
    );
    assert!(displayed.caret_position(field, f32::NAN, 0.0).is_none());
}

#[test]
fn current_layout_proof_rejects_scroll_rebuild_and_same_generation_recreation() {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    element(&mut dom, root, "div", "height:600px;");
    let mut retained = layout(&dom);
    let displayed = retained.presented_input(&WindowDom::document(&dom));
    assert!(displayed.matches_layout(&retained));
    assert!(!displayed.matches_layout(&layout(&dom)));
    retained.set_viewport_scroll((0.0, 10.0));
    assert!(!displayed.matches_layout(&retained));
    retained.set_viewport_scroll((0.0, 0.0));
    assert!(displayed.matches_layout(&retained));
    rebuild(&mut retained, &mut dom);
    assert!(!displayed.matches_layout(&retained));
}
