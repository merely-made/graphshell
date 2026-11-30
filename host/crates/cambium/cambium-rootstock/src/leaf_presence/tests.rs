// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use layout_dom_api::LayoutDomMut;

use crate::ScriptedDom;

use super::*;

fn element(dom: &mut ScriptedDom, parent: NodeId, tag: &str) -> NodeId {
    let node = dom.create_element(cambium::html_qual(tag));
    dom.append_child(parent, node);
    node
}

fn row(dom: &mut ScriptedDom, strip: NodeId) -> NodeId {
    let row = dom.create_element(cambium::html_qual("div"));
    for _ in 0..2 {
        let cell = element(dom, row, "span");
        let label = dom.create_text("cell");
        dom.append_child(cell, label);
    }
    dom.append_child(strip, row);
    row
}

fn refresh(cache: &mut LeafPresence, dom: &mut ScriptedDom, mount: NodeId) -> (bool, usize) {
    let mut mutations = Vec::new();
    dom.drain_mutations(&mut mutations);
    take_discovery_visits();
    let contains_leaf = cache.refresh(&WindowDom::new(dom, mount), &mutations);
    (contains_leaf, take_discovery_visits())
}

#[test]
fn warm_leafless_row_shifts_visit_only_the_entering_subtree() {
    for window in [4, 8, 12] {
        let mut dom = ScriptedDom::new();
        let document = dom.document();
        let mount = element(&mut dom, document, "main");
        let strip = element(&mut dom, mount, "div");
        let mut rows: Vec<_> = (0..window).map(|_| row(&mut dom, strip)).collect();
        let mut cache = LeafPresence::default();

        // Each row has two element children and two text descendants.
        assert_eq!(
            refresh(&mut cache, &mut dom, mount),
            (false, 2 + 5 * window)
        );
        for _ in 0..2 {
            dom.remove(rows.remove(0));
            rows.push(row(&mut dom, strip));
            assert_eq!(refresh(&mut cache, &mut dom, mount), (false, 5));
        }
        assert_eq!(refresh(&mut cache, &mut dom, mount), (false, 0));
    }
}

#[test]
fn silent_shadow_realization_and_drained_records_reveal_raw_leaf_tags() {
    let mut dom = ScriptedDom::new();
    let document = dom.document();
    let mount = element(&mut dom, document, "main");
    let host = element(&mut dom, mount, "section");
    let template = element(&mut dom, host, "template");
    dom.set_attribute(template, cambium::attr_qual("shadowrootmode"), "open");
    let contents = dom.ensure_template_contents(template);
    let legacy_leaf = element(&mut dom, contents, "chisel-leaf");
    let mut cache = LeafPresence::default();
    assert_eq!(refresh(&mut cache, &mut dom, mount), (false, 3));

    let roots = dom.realize_declarative_shadow_roots(host);
    let [shadow] = roots.as_slice() else {
        panic!("the declarative template becomes a shadow root");
    };
    assert!(dom.pending_mutations().1.is_empty());
    assert_eq!(refresh(&mut cache, &mut dom, mount), (true, 2));
    dom.remove(legacy_leaf);
    assert_eq!(refresh(&mut cache, &mut dom, mount), (false, 0));

    let leaf = element(&mut dom, *shadow, "custom-leaf");
    let mut drained = Vec::new();
    dom.drain_mutations(&mut drained);
    assert!(!drained.is_empty(), "another consumer took the insertion");
    assert_eq!(refresh(&mut cache, &mut dom, mount), (true, 4));
    dom.remove(leaf);
    assert_eq!(refresh(&mut cache, &mut dom, mount), (false, 0));
}
