// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use super::*;
use crate::{DomHandle, GenetAppRunner, Key, KeyEvent, NamedKey};
use genet_scripted_dom::ScriptedDom;
use layout_dom_api::LayoutDom;
use std::cell::RefCell;

#[test]
fn compass_follows_the_target_not_its_title_and_keeps_focus() {
    let dom: DomHandle = Rc::new(RefCell::new(ScriptedDom::new()));
    let mut runner = GenetAppRunner::<_, _, _, ()>::new(
        dom.clone(),
        |step: &u8| {
            let page = Some(HistoryTarget::Page);
            let trail = Some(HistoryTarget::Trail("Previous page".into()));
            let (back, forward) = match step {
                0 => (page, trail),
                1 => (trail, page),
                _ => (None, None),
            };
            scope_controls(
                ScopeControls {
                    back,
                    forward,
                    hint: Some(ScopeDirection::Back),
                    ..Default::default()
                },
                |step: &mut u8, cmd: ScopeCommand<()>| {
                    if cmd == ScopeCommand::Navigate(ScopeDirection::Back) {
                        *step += 1;
                    }
                },
            )
        },
        0u8,
    );
    let root = runner.root();
    let group = |class| dom.borrow().all_with_class(root, class)[0];
    let check = |class, label: &str, count| {
        let node = group(class);
        let dom = dom.borrow();
        let html = dom.outer_html(node);
        assert!(html.contains(&format!("aria-label=\"{label}\"")), "{html}");
        assert_eq!(dom.all_with_class(node, "scope-arrow").len(), count);
        assert_eq!(html.contains("scope-trail-step"), count == 2);
    };
    check("scope-back", "Back: Previous page", 1);
    check("scope-forward", "Forward: Trail to Previous page", 2);
    let back = group("shell-control");
    runner.set_focus(Some(back));
    runner.dispatch_key(KeyEvent::new(Key::Named(NamedKey::Enter)));
    assert_eq!(runner.focus(), Some(back));
    check("scope-back", "Back: Trail to Previous page", 2);
    check("scope-forward", "Forward: Next page", 1);
    let tip = group("scope-tooltip");
    assert!(
        dom.borrow()
            .outer_html(tip)
            .contains("Back: Trail to Previous page")
    );
    runner.dispatch_key(KeyEvent::new(Key::Named(NamedKey::Enter)));
    check("scope-back", "Back", 1);
    check("scope-forward", "Forward", 1);
    assert!(
        dom.borrow()
            .all_with_class(root, "scope-tooltip")
            .is_empty()
    );
}
