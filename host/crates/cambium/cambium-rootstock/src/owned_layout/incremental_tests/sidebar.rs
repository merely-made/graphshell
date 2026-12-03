// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::*;

fn check_selection(document: &List, layout: &OwnedLayout, fresh: &OwnedLayout, label: NodeId) {
    let sources = [label, document.rows[0].label, document.rows[1].label];
    let values = sources.map(|source| document.dom.text(source).unwrap());
    let forward = TextRange {
        anchor_node: label,
        anchor_offset: 0,
        focus_node: sources[2],
        focus_offset: values[2].len(),
    };
    let reverse = TextRange {
        anchor_node: forward.focus_node,
        anchor_offset: forward.focus_offset,
        focus_node: forward.anchor_node,
        focus_offset: forward.anchor_offset,
    };
    let expected = fresh.fragments.text_selection(forward).unwrap();
    assert_eq!(expected.source_nodes, sources);
    assert_eq!(expected.text.replace('\n', ""), values.concat());
    assert!(expected.rects.len() >= 2, "selection spans distinct lines");
    for range in [forward, reverse] {
        let selection = layout.fragments.text_selection(range).unwrap();
        assert_eq!(selection.range, forward);
        assert_eq!(selection, expected);
    }
}

fn paint(layout: &mut OwnedLayout, dom: &ScriptedDom) -> Vec<PaintCmd> {
    let size = DeviceIntSize::new(VIEWPORT.0 as i32, VIEWPORT.1 as i32);
    layout
        .emit_paint_list_with_leaves(dom, size, None, |_| None, |_| None)
        .commands()
        .to_vec()
}

fn scroll_to_bottom(layout: &mut OwnedLayout) -> (f32, f32) {
    layout.set_viewport_scroll((0.0, f32::MAX));
    layout.viewport_scroll()
}

#[test]
fn sidebar_label_and_wrapping_paragraph_match_fresh_layout_as_the_document_grows() {
    const SHEET: &str = "
        .sidebar { position:absolute; left:0; top:0; width:96px; height:32px; }
        .label { width:96px; height:18px; overflow:auto; white-space:nowrap; }
        .article { position:absolute; left:110px; top:246px; width:220px; height:32px; overflow:visible; }
        .sidebar, p { font-size:14px; line-height:18px; }
        p { display:block; margin:0; }";
    let mut sidebar_work = None;
    for paragraphs in [4, 8, 12] {
        let mut dom = ScriptedDom::new();
        let root = dom.document();
        let sidebar = dom.create_element(name("div"));
        dom.set_attribute(sidebar, name("class"), "sidebar");
        let label_box = dom.create_element(name("div"));
        dom.set_attribute(label_box, name("class"), "label");
        let label = dom.create_text("Open the selected document in the current window");
        dom.append_child(label_box, label);
        dom.append_child(sidebar, label_box);
        dom.append_child(root, sidebar);
        let article = dom.create_element(name("div"));
        dom.set_attribute(article, name("class"), "article");
        dom.append_child(root, article);
        let mut rows = Vec::new();
        for index in 0..paragraphs {
            let node = dom.create_element(name("p"));
            let label = dom.create_text(&format!("Paragraph {index}"));
            dom.append_child(node, label);
            dom.append_child(article, node);
            rows.push(Row { node, label });
        }
        dom.drain_mutations(&mut Vec::new());
        let mut document = List {
            dom,
            list: article,
            rows,
            sheet: SHEET,
        };
        let mut layout = document.session();
        layout.set_element_scroll(&document.dom, HashMap::from([(label_box, (f32::MAX, 0.0))]));
        assert!(
            layout.element_scroll()[&label_box].0 > 0.0,
            "long label scrolls"
        );
        let original_bottom = scroll_to_bottom(&mut layout);
        assert!(original_bottom.1 > 0.0, "paragraphs overflow the viewport");
        layout.set_viewport_scroll((0.0, 0.0));
        let mut before = paint(&mut layout, &document.dom);
        assert!(!before.is_empty());
        assert_eq!(before, paint(&mut layout, &document.dom), "unchanged frame");
        let paragraph_rects = |layout: &OwnedLayout, document: &List| {
            document
                .rows
                .iter()
                .map(|row| layout.painted_rect(&document.dom, row.node).unwrap())
                .collect::<Vec<_>>()
        };
        let original_rects = paragraph_rects(&layout, &document);
        let article_rect = layout.painted_rect(&document.dom, article).unwrap();
        let first_paragraph = document.rows[0].label;
        for (stage, text_node, replacement) in [
            ("sidebar", label, "Shut"),
            (
                "wrap",
                first_paragraph,
                "The paragraph now needs several lines of text, and each following paragraph must move down to make room.",
            ),
            ("shrink", first_paragraph, "Paragraph 0"),
        ] {
            document.dom.set_text(text_node, replacement);
            let mut mutations = Vec::new();
            document.dom.drain_mutations(&mut mutations);
            let counted = crate::projection_tests::CountedDom::new(&document.dom);
            let retained = layout.rebuild(&counted, VIEWPORT.0, VIEWPORT.1, &mutations, true);
            let (parent_requests, child_requests) = counted.traversal_requests();
            if stage == "shrink" {
                assert_eq!(
                    layout.viewport_scroll(),
                    original_bottom,
                    "rebuild clamps the old bottom"
                );
                layout.set_viewport_scroll((0.0, 0.0));
            }
            assert_eq!(
                layout.element_scroll()[&label_box],
                (0.0, 0.0),
                "short label clamps its offset"
            );
            document.assert_equivalent(&mut layout, false, stage);
            let mut fresh = document.session();
            fresh.set_element_scroll(&document.dom, HashMap::from([(label_box, (f32::MAX, 0.0))]));
            assert_eq!(layout.element_scroll(), fresh.element_scroll());
            check_selection(&document, &layout, &fresh, label);
            let after = paint(&mut layout, &document.dom);
            assert_eq!(
                after,
                paint(&mut fresh, &document.dom),
                "{stage} paint at the top"
            );
            assert_ne!(before, after, "edited text must change paint");
            // Equal commands at the same index in these two emitted lists.
            // Inserting a command can shift later ones out of matching slots.
            let equal_command_slots = before.iter().zip(&after).filter(|(a, b)| a == b).count();
            let restyle = layout.style.last_stats();
            let work = layout.borrowed_work;
            eprintln!(
                "{stage} paragraphs={paragraphs} retained={retained} route={:?} restyled={} \
                 parent_requests={parent_requests} child_requests={child_requests} \
                 local_formatted={} resulting_boxes={} resulting_fragments={} \
                 paint_before={} paint_after={} equal_command_slots={equal_command_slots}",
                work.route,
                restyle.restyled_elements,
                work.formatted_fragments,
                layout.fragments.boxes().len(),
                layout.fragments.fragments().len(),
                before.len(),
                after.len()
            );
            let rects = paragraph_rects(&layout, &document);
            assert_eq!(
                layout.painted_rect(&document.dom, article),
                Some(article_rect)
            );
            let bottom = scroll_to_bottom(&mut layout);
            eprintln!(
                "{stage} paragraphs={paragraphs} viewport_scroll_max_y={}",
                bottom.1
            );
            assert_eq!(
                bottom,
                scroll_to_bottom(&mut fresh),
                "{stage} scroll bounds"
            );
            assert_eq!(
                paint(&mut layout, &document.dom),
                paint(&mut fresh, &document.dom),
                "{stage} paint at the bottom"
            );
            if text_node == label {
                assert!(retained && work.formatted_fragments > 0);
                assert!(work.reused_text_boxes && work.reused_text_source_order);
                assert!(work.document_scroll_extent_unchanged);
                let counts = (
                    restyle.restyled_elements,
                    work.formatted_fragments,
                    child_requests,
                );
                assert_eq!(*sidebar_work.get_or_insert(counts), counts);
                assert_eq!(rects, original_rects, "independent document geometry");
                assert_eq!(bottom, original_bottom);
                layout.set_viewport_scroll((0.0, 0.0));
            } else if stage == "wrap" {
                assert!(rects[0].3 > original_rects[0].3, "first paragraph wraps");
                for (now, old) in rects[1..].iter().zip(&original_rects[1..]) {
                    assert!(now.1 > old.1, "later paragraph moves down");
                }
                assert!(
                    bottom.1 > original_bottom.1,
                    "visible descendant overflow expands the scroll range"
                );
                // Leave the viewport at the new bottom for the subsequent shrink.
            } else {
                assert_eq!(rects, original_rects);
                assert_eq!(bottom, original_bottom);
            }
            before = after;
        }
    }
}
