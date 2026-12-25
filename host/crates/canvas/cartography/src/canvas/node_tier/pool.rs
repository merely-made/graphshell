use genet_scripted_dom::{NodeId as DomNodeId, ScriptedDom};
use layout_dom_api::{LayoutDom, LayoutDomMut};

use crate::canvas::build::{HIDDEN, qual, set_style, stage_style};

pub(crate) struct PoolDom {
    pub gnode: DomNodeId,
    pub caption: DomNodeId,
    pub label: String,
    pub hidden: bool,
}

pub(crate) fn build_stage() -> (ScriptedDom, DomNodeId) {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let stage = dom.create_element(qual("div"));
    dom.set_attribute(stage, qual("class"), "stage");
    dom.set_attribute(stage, qual("style"), &stage_style(None));
    dom.append_child(root, stage);
    (dom, stage)
}

pub(crate) fn add_elements(
    dom: &mut ScriptedDom,
    stage: DomNodeId,
    before: Option<DomNodeId>,
    caption_style: &str,
    count: usize,
) -> Vec<PoolDom> {
    (0..count)
        .map(|_| {
            let gnode = dom.create_element(qual("div"));
            dom.set_attribute(gnode, qual("class"), "gnode");
            dom.set_attribute(gnode, qual("style"), HIDDEN);
            let caption = dom.create_element(qual("div"));
            dom.set_attribute(caption, qual("class"), "gcaption");
            set_style(dom, caption, caption_style);
            dom.append_child(gnode, caption);
            dom.insert_before(stage, gnode, before);
            PoolDom {
                gnode,
                caption,
                label: String::new(),
                hidden: true,
            }
        })
        .collect()
}
