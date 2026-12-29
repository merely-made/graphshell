use std::path::Path;

pub mod dom_view;
pub mod authoring;

pub mod mod_loader;

pub mod runtime;

use genet_scripted_dom::ScriptedDom;
use guest_sandbox::{Budget, Floor, Guest, GuestStore, guarded_engine};
use layout_dom_api::{LayoutDom, LayoutDomMut, LocalName, Namespace, QualName};
use wasmtime::Engine;
use wasmtime::component::{Component, HasSelf, Linker};

pub use guest_sandbox::engine_config;

wasmtime::component::bindgen!({
    path: "../wit",
    world: "document-core",
    exports: { default: async },
    imports: { default: async },
    with: {
        "mere:script/log": guest_sandbox::log,
        "mere:script/caps": guest_sandbox::caps,
    },
});

use crate::mere::script::document::DocumentView;

pub(crate) fn content_hash(kind: &str, text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in kind.bytes().chain(std::iter::once(0)).chain(text.bytes()) {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn qual(local: &str) -> QualName {
    QualName::new(None, Namespace::from(""), LocalName::from(local))
}

fn seed_dom() -> ScriptedDom {
    let mut dom = ScriptedDom::new();
    let root = dom.document();
    let body = dom.create_element(qual("body"));
    dom.append_child(root, body);
    for t in ["Intro paragraph.", "Second paragraph."] {
        let p = dom.create_element(qual("p"));
        dom.append_child(body, p);
        let text = dom.create_text(t);
        dom.append_child(p, text);
    }
    dom
}

mod builder;
mod capabilities;
mod check;
mod fixture;
mod host;
mod net;
mod origins;
mod page;
mod script;

pub use builder::*;
pub use capabilities::*;
pub use check::*;
pub use fixture::*;
pub use host::*;
pub use net::*;
pub use origins::*;
pub use page::*;
pub use script::*;
