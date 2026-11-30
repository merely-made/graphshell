// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use genet_scripted_dom::ScriptedDom;
use layout_dom_api::{DomMutation, LayoutDomMut};

use super::*;

fn element(dom: &mut ScriptedDom, parent: NodeId, name: &str) -> NodeId {
    let node = dom.create_element(cambium::html_qual(name));
    dom.append_child(parent, node);
    node
}

fn drain(dom: &mut ScriptedDom) -> Vec<DomMutation<NodeId>> {
    let mut mutations = Vec::new();
    dom.drain_mutations(&mut mutations);
    mutations
}

fn assert_child_links(dom: &impl LayoutDom<NodeId = NodeId>, parent: NodeId, children: &[NodeId]) {
    assert!(dom.dom_children(parent).eq(children.iter().copied()));
    assert!(dom.flat_children(parent).eq(children.iter().copied()));
    for (index, child) in children.iter().copied().enumerate() {
        assert_eq!(dom.parent(child), Some(parent));
        assert_eq!(
            dom.prev_sibling(child),
            index.checked_sub(1).map(|i| children[i])
        );
        assert_eq!(dom.next_sibling(child), children.get(index + 1).copied());
    }
}

#[test]
fn a_drained_journal_gap_uses_a_full_snapshot_and_reopens_incremental_capture() {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let parent = element(&mut dom, root, "div");
    let text = dom.create_text("displayed");
    dom.append_child(parent, text);
    drain(&mut dom);
    let mut cache = FrozenDomCapture::default();
    let (displayed, _) = cache.capture(&WindowDom::document(&dom));

    dom.set_text(text, "lost from the journal");
    assert_eq!(drain(&mut dom).len(), 1);
    let child = element(&mut dom, parent, "span");
    let mutations = drain(&mut dom);
    let view = WindowDom::document(&dom);
    cache.record_mutations(&view, mutations);
    let (fresh, fallback) = cache.capture(&view);
    assert!(fallback.full_capture);
    assert_eq!(fallback.copied_nodes, 4);
    assert_eq!(fresh.text(text), Some("lost from the journal"));
    assert_eq!(displayed.text(text), Some("displayed"));
    assert!(!displayed.is_live(child));
    assert_child_links(&fresh, parent, &[text, child]);
    assert_child_links(&view, parent, &[text, child]);

    dom.set_text(text, "incremental again");
    let mutations = drain(&mut dom);
    let view = WindowDom::document(&dom);
    cache.record_mutations(&view, mutations);
    let (later, incremental) = cache.capture(&view);
    assert!(!incremental.full_capture);
    assert_eq!(
        (incremental.copied_nodes, incremental.removed_nodes),
        (1, 0)
    );
    assert_eq!(later.text(text), Some("incremental again"));
    assert_eq!(fresh.text(text), Some("lost from the journal"));
}

#[test]
fn moving_a_middle_sibling_repairs_both_edges_and_shares_the_kept_subtree() {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let parent = element(&mut dom, root, "div");
    let [a, b, c, d, e, f] = [(); 6].map(|()| element(&mut dom, parent, "span"));
    let kept = element(&mut dom, d, "em");
    drain(&mut dom);
    let mut cache = FrozenDomCapture::default();
    let (displayed, _) = cache.capture(&WindowDom::document(&dom));

    dom.move_before(parent, d, Some(b));
    let mutations = drain(&mut dom);
    let view = WindowDom::document(&dom);
    cache.record_mutations(&view, mutations);
    let (prepared, work) = cache.capture(&view);
    assert!(!work.full_capture);
    assert_eq!((work.copied_nodes, work.removed_nodes), (6, 0));
    assert_child_links(&displayed, parent, &[a, b, c, d, e, f]);
    assert_child_links(&prepared, parent, &[a, d, b, c, e, f]);
    assert_child_links(&view, parent, &[a, d, b, c, e, f]);
    assert_child_links(&prepared, d, &[kept]);
    assert!(std::ptr::eq(
        &displayed.nodes[&kept],
        &prepared.nodes[&kept]
    ));
    assert!(std::ptr::eq(&displayed.nodes[&f], &prepared.nodes[&f]));
}

#[test]
fn replacing_children_then_reparenting_an_old_child_updates_destination_neighbors() {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let source = element(&mut dom, root, "div");
    let moved = element(&mut dom, source, "span");
    let moved_child = element(&mut dom, moved, "em");
    let removed = element(&mut dom, source, "span");
    let removed_child = element(&mut dom, removed, "em");
    let destination = element(&mut dom, root, "div");
    let before = element(&mut dom, destination, "span");
    let after = element(&mut dom, destination, "span");
    drain(&mut dom);
    let mut cache = FrozenDomCapture::default();
    let (displayed, _) = cache.capture(&WindowDom::document(&dom));

    dom.set_inner_html(source, "<b></b>");
    dom.insert_before(destination, moved, Some(after));
    let mutations = drain(&mut dom);
    let view = WindowDom::document(&dom);
    assert!(matches!(
        mutations.first(),
        Some(DomMutation::SubtreeReplaced { node }) if *node == source
    ));
    cache.record_mutations(&view, mutations);
    let (prepared, work) = cache.capture(&view);
    let replacement = view.dom_children(source).next().expect("new child");
    assert!(!work.full_capture);
    assert_eq!(work.removed_nodes, 2);
    assert_child_links(&displayed, source, &[moved, removed]);
    assert_child_links(&displayed, destination, &[before, after]);
    assert_child_links(&view, destination, &[before, moved, after]);
    assert_child_links(&prepared, source, &[replacement]);
    assert_child_links(&prepared, destination, &[before, moved, after]);
    assert_child_links(&prepared, moved, &[moved_child]);
    assert!(!prepared.is_live(removed) && !prepared.is_live(removed_child));
}

#[test]
fn a_textarea_child_edit_also_refreshes_its_parent_form_value() {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let field = element(&mut dom, root, "textarea");
    let text = dom.create_text("displayed value");
    dom.append_child(field, text);
    drain(&mut dom);
    let mut cache = FrozenDomCapture::default();
    let (displayed, _) = cache.capture(&WindowDom::document(&dom));

    dom.set_text(text, "updated value");
    let mutations = drain(&mut dom);
    let view = WindowDom::document(&dom);
    assert!(matches!(
        mutations.as_slice(),
        [DomMutation::CharacterDataChanged { node }] if *node == text
    ));
    cache.record_mutations(&view, mutations);
    let (prepared, work) = cache.capture(&view);
    assert!(!work.full_capture);
    assert_eq!((work.copied_nodes, work.removed_nodes), (2, 0));
    assert_eq!(
        displayed.form_control_state(field).unwrap().value,
        "displayed value"
    );
    assert_eq!(
        prepared.form_control_state(field),
        view.form_control_state(field)
    );
    assert_eq!(
        prepared.form_control_state(field).unwrap().value,
        "updated value"
    );
}
