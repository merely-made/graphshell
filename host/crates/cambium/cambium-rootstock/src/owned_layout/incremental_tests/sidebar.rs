// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use super::*;

const WRAPPED: &str = "The paragraph now needs several lines of text, and each following paragraph must move down to make room.";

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

fn paint(layout: &mut OwnedLayout, dom: &ScriptedDom) -> (LiveryPaintList, (usize, usize)) {
    let counted = crate::projection_tests::CountedDom::new(dom);
    let size = DeviceIntSize::new(VIEWPORT.0 as i32, VIEWPORT.1 as i32);
    let list = layout.emit_paint_list_with_leaves(&counted, size, None, |_| None, |_| None);
    (list, counted.traversal_requests())
}

// Exercise the independent full emitter even if Rootstock has a reusable paint list.
fn fresh_paint(layout: &mut OwnedLayout, dom: &ScriptedDom) -> (LiveryPaintList, (usize, usize)) {
    let counted = crate::projection_tests::CountedDom::new(dom);
    let list = emit_paint_list_with_text_system_scrolled_with_images(
        &counted,
        &layout.styles,
        &layout.fragments,
        DeviceIntSize::new(VIEWPORT.0 as i32, VIEWPORT.1 as i32),
        layout.generation,
        &mut layout.text,
        &layout.element_scroll,
        &HostImageLookup {
            bytes: &layout.images,
            vectors: layout.vectors.as_ref(),
        },
    );
    (
        list.scrolled(-layout.viewport_scroll.0, -layout.viewport_scroll.1),
        counted.traversal_requests(),
    )
}

fn assert_same_paint(actual: &LiveryPaintList, fresh: &LiveryPaintList, stage: &str) {
    assert_eq!(actual.commands(), fresh.commands(), "{stage} commands");
    // Font and image payloads include the bytes. Keep them out of failure output.
    assert!(actual.fonts() == fresh.fonts(), "{stage} font resources");
    assert!(actual.images() == fresh.images(), "{stage} image resources");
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
    let mut sidebar_paint = Vec::new();
    let mut scrolled_paint = None;
    let mut article_first_paint = None;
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
        let mut before = {
            let (initial, _) = paint(&mut layout, &document.dom);
            assert!(!initial.commands().is_empty());
            assert_same_paint(
                &paint(&mut layout, &document.dom).0,
                &initial,
                "unchanged frame",
            );
            initial.commands().to_vec()
        };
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
            ("wrap", first_paragraph, WRAPPED),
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
            // Count the first paint after rebuild. The geometry equivalence helper
            // below also paints, which would otherwise warm the cache first.
            let (list, (paint_parents, paint_children)) = paint(&mut layout, &document.dom);
            let paint_work = layout.paint_cache.work();
            let mut fresh = document.session();
            fresh.set_element_scroll(&document.dom, HashMap::from([(label_box, (f32::MAX, 0.0))]));
            assert_eq!(layout.element_scroll(), fresh.element_scroll());
            check_selection(&document, &layout, &fresh, label);
            let (fresh_top, (fresh_parents, fresh_children)) =
                fresh_paint(&mut fresh, &document.dom);
            assert_same_paint(&list, &fresh_top, stage);
            assert!(
                !fresh_top.fonts().is_empty(),
                "fixture must paint real text"
            );
            let after = list.commands().to_vec();
            assert_ne!(before, after, "edited text must change paint");
            document.assert_equivalent(&mut layout, false, stage);
            // Equal commands at the same index in these two emitted lists.
            // Inserting a command can shift later ones out of matching slots.
            let equal_command_slots = before.iter().zip(&after).filter(|(a, b)| a == b).count();
            let restyle = layout.style.last_stats();
            let work = layout.borrowed_work;
            eprintln!(
                "{stage} paragraphs={paragraphs} retained={retained} route={:?} restyled={} \
                 parent_requests={parent_requests} child_requests={child_requests} \
                 local_formatted={} resulting_boxes={} resulting_fragments={} \
                 paint_work={paint_work:?} paint_parent_requests={paint_parents} paint_child_requests={paint_children} \
                 fresh_paint_parent_requests={fresh_parents} fresh_paint_child_requests={fresh_children} \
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
            // Paint from a cold reference at the bottom too. A bug in scroll
            // invalidation could otherwise be shared by both warm sessions.
            let mut fresh_bottom = document.session();
            assert_eq!(
                bottom,
                scroll_to_bottom(&mut fresh_bottom),
                "{stage} scroll bounds"
            );
            assert_same_paint(
                &paint(&mut layout, &document.dom).0,
                &fresh_paint(&mut fresh_bottom, &document.dom).0,
                stage,
            );
            if text_node == label {
                assert!(
                    paint_work.reused,
                    "sidebar edit must reuse the painted article"
                );
                assert!(paint_work.nodes_emitted > 0 && paint_work.commands_emitted > 0);
                assert!(paint_work.commands_emitted < fresh_top.commands().len());
                sidebar_paint.push((
                    paint_parents,
                    paint_children,
                    paint_work.nodes_emitted,
                    paint_work.commands_emitted,
                    paint_work.commands_moved,
                ));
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
        assert_eq!(layout.viewport_scroll(), original_bottom);
        check_scrolled_edits(&mut document, &mut layout, label, &mut scrolled_paint);
        let counts = check_article_first(&mut document, &mut layout, sidebar, label_box, label);
        assert_eq!(*article_first_paint.get_or_insert(counts), counts);
        if paragraphs == 4 {
            check_paint_invalidation(&mut document, &mut layout, label);
        }
    }
    assert_eq!(
        sidebar_paint, [sidebar_paint[0]; 3],
        "sidebar paint traversal grew"
    );
}

type PaintCounts = ((usize, usize), genet_livery::RetainedPaintWork);

fn check_scrolled_edits(
    document: &mut List,
    layout: &mut OwnedLayout,
    label: NodeId,
    scrolled_paint: &mut Option<PaintCounts>,
) {
    let paragraphs = document.rows.len();
    let original_bottom = layout.viewport_scroll();
    // Keep the viewport transform live across consecutive edits. Its
    // commands surround the document, including the retained article.
    assert!(original_bottom.1 > 0.0);
    drop(paint(layout, &document.dom));
    for replacement in ["Open", "Shut"] {
        document.dom.set_text(label, replacement);
        assert!(rebuild(document, layout));
        let (painted, requests) = paint(layout, &document.dom);
        let work = layout.paint_cache.work();
        assert!(work.reused && work.nodes_emitted > 0 && work.commands_emitted > 0);
        let counts = (requests, work);
        assert_eq!(*scrolled_paint.get_or_insert(counts), counts);
        let mut fresh = document.session();
        assert_eq!(scroll_to_bottom(&mut fresh), original_bottom);
        assert_same_paint(
            &painted,
            &fresh_paint(&mut fresh, &document.dom).0,
            "scrolled label",
        );
        eprintln!("scrolled label paragraphs={paragraphs} {work:?} traversal={requests:?}");
    }
}

fn check_article_first(
    document: &mut List,
    layout: &mut OwnedLayout,
    sidebar: NodeId,
    label_box: NodeId,
    label: NodeId,
) -> PaintCounts {
    let paragraphs = document.rows.len();
    // A higher stacking level paints the sidebar after the article. Shrinking
    // the scrolled label now removes two commands at the other end of the list.
    layout.set_viewport_scroll((0.0, 0.0));
    document
        .dom
        .set_attribute(sidebar, name("style"), "z-index:1");
    document
        .dom
        .set_text(label, "Open the selected document in the current window");
    rebuild(document, layout);
    layout.set_element_scroll(&document.dom, HashMap::from([(label_box, (f32::MAX, 0.0))]));
    assert!(layout.element_scroll()[&label_box].0 > 0.0);
    let old_count = paint(layout, &document.dom).0.commands().len();
    document.dom.set_text(label, "Shut");
    assert!(rebuild(document, layout));
    let (last_label, requests) = paint(layout, &document.dom);
    assert_eq!(old_count, last_label.commands().len() + 2);
    let drawn = last_label
        .commands()
        .iter()
        .filter_map(|cmd| match cmd {
            PaintCmd::DrawText(run) => Some(run.placement.bounds.min.x),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(
        drawn.first().unwrap() > drawn.last().unwrap(),
        "article paints first"
    );
    let work = layout.paint_cache.work();
    assert!(work.reused);
    assert_same_paint(
        &last_label,
        &fresh_paint(&mut document.session(), &document.dom).0,
        "article first",
    );
    eprintln!("article-first paragraphs={paragraphs} {work:?} traversal={requests:?}");
    (requests, work)
}

fn rebuild(document: &mut List, layout: &mut OwnedLayout) -> bool {
    let mut mutations = Vec::new();
    document.dom.drain_mutations(&mut mutations);
    assert!(!mutations.is_empty());
    layout.rebuild(&document.dom, VIEWPORT.0, VIEWPORT.1, &mutations, true)
}

fn check_paint_invalidation(document: &mut List, layout: &mut OwnedLayout, label: NodeId) {
    // Skip the paint of a wrapping article edit, then update the fixed label.
    // Reusing the older article commands here would leave its text on one line.
    layout.set_viewport_scroll((0.0, 0.0));
    let _ = paint(layout, &document.dom);
    document.dom.set_text(document.rows[0].label, WRAPPED);
    rebuild(document, layout);
    document.dom.set_text(label, "Open");
    assert!(rebuild(document, layout));
    assert_same_paint(
        &paint(layout, &document.dom).0,
        &fresh_paint(&mut document.session(), &document.dom).0,
        "unpainted article wrap before label edit",
    );

    // Move a different element's scroll offset between paints. The label's
    // geometry alone cannot account for the paragraph's new scroll transform.
    let paragraph = document.rows[1].node;
    document.dom.set_attribute(
        paragraph,
        name("style"),
        "width:32px;white-space:nowrap;overflow:auto",
    );
    rebuild(document, layout);
    let _ = paint(layout, &document.dom);
    let requested = HashMap::from([(paragraph, (f32::MAX, 0.0))]);
    layout.set_element_scroll(&document.dom, requested.clone());
    document.dom.set_text(label, "Close");
    assert!(rebuild(document, layout));
    assert!(layout.element_scroll()[&paragraph].0 > 0.0);
    let mut fresh = document.session();
    fresh.set_element_scroll(&document.dom, requested);
    assert_same_paint(
        &paint(layout, &document.dom).0,
        &fresh_paint(&mut fresh, &document.dom).0,
        "scrolled article paragraph before label edit",
    );
}
