//! Native single-window embedding. Dropping this host ends its local jobs.
use crate::{CSS, Element, Pane, render};
use cambium_genet_winit_host::{FocusedTextSlot, HostHooks, HostOptions, Init, inert_hooks};
use layout_dom_api::{LayoutDom, LocalName, Namespace};

pub type Logic = fn(&Pane) -> Element;
pub type Hooks = HostHooks<Pane, Logic, Element>;

pub fn hooks() -> Hooks {
    let mut hooks: Hooks = inert_hooks();
    hooks.frame = Box::new(|ctx| {
        if ctx.runner.state().busy() && ctx.runner.update_deferred(Pane::poll) {
            ctx.runner.update(|_| {});
        }
        ctx.runner.state().busy()
    });
    hooks.focused_text = Box::new(|runner| {
        let node = runner.focus()?;
        let dom = runner.dom();
        let dom = dom.borrow();
        let class = dom.attribute(node, &Namespace::from(""), &LocalName::from("class"))?;
        class
            .split_ascii_whitespace()
            .any(|s| s == "wasi-input")
            .then(|| FocusedTextSlot {
                node,
                get: Box::new(Pane::field),
                get_mut: Box::new(Pane::field_mut),
            })
    });
    hooks
}

pub fn init(state: Pane) -> Init<Pane, Logic> {
    Init {
        state,
        logic: render as Logic,
        sheet: format!(
            "{} body {{ margin: 0; background-color: #141c28; }}\n{}",
            cambium::SHELL_CSS,
            CSS
        ),
        fonts: Vec::new(),
        images: Vec::new(),
    }
}

pub fn window() -> HostOptions {
    HostOptions {
        title: "Graphshell · WASI".into(),
        initial_logical_size: (810., 620.),
        ..HostOptions::default()
    }
}
