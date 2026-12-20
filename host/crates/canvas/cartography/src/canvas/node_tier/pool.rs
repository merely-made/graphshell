use genet_scripted_dom::{NodeId as DomNodeId, ScriptedDom};
use layout_dom_api::{LayoutDom, LayoutDomMut};

use crate::canvas::build::{qual, stage_style};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DomMode {
    Full,
    Bounded(usize),
}

pub(crate) struct PoolDom {
    pub gnode: DomNodeId,
    pub caption: DomNodeId,
    pub label: String,
    pub hidden: bool,
}

pub(crate) fn build_bounded_pool_dom(capacity: usize) -> (ScriptedDom, Vec<PoolDom>, DomNodeId) {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let stage = dom.create_element(qual("div"));
    dom.set_attribute(stage, qual("class"), "stage");
    dom.set_attribute(stage, qual("style"), &stage_style(None));
    dom.append_child(root, stage);
    let slots = (0..capacity)
        .map(|_| {
            let gnode = dom.create_element(qual("div"));
            dom.set_attribute(gnode, qual("class"), "gnode");
            dom.set_attribute(gnode, qual("style"), HIDDEN);
            let caption = dom.create_element(qual("div"));
            dom.set_attribute(caption, qual("class"), "gcaption");
            dom.append_child(gnode, caption);
            dom.append_child(stage, gnode);
            PoolDom {
                gnode,
                caption,
                label: String::new(),
                hidden: true,
            }
        })
        .collect();
    (dom, slots, stage)
}

pub(crate) const HIDDEN: &str = "display: none;";
