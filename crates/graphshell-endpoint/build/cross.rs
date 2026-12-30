//! Structural conversions only. Both the native and boundary types come from upstream.
use heck::ToUpperCamelCase;
use wit_bindgen_core::wit_parser::{InterfaceId, Resolve, TypeDefKind};
use wit_bindgen_rust::to_rust_ident as ident;

fn type_name(name: &str) -> String {
    let camel = name.to_upper_camel_case();
    if camel == "Self" {
        format!("{camel}_")
    } else {
        camel
    }
}

pub fn generate(resolve: &Resolve, id: InterfaceId, home: &str) -> String {
    let interface = resolve.interfaces[id].name.as_deref().unwrap();
    let mut out = format!(
        "#[macro_export]\nmacro_rules! cross_{} {{\n    ($theirs:path) => {{\n        \
         const _: () = {{\n            use $theirs as t;\n            use {home} as w;\n            \
         #[allow(unused_imports)] use $crate::Cross as _;\n",
        ident(interface)
    );
    for (name, &ty) in &resolve.interfaces[id].types {
        for (a, b) in [("w", "t"), ("t", "w")] {
            out.push_str(&crossing(&resolve.types[ty].kind, &type_name(name), a, b));
        }
    }
    out.push_str("        };\n    };\n}\n");
    out
}

fn crossing(kind: &TypeDefKind, rust: &str, a: &str, b: &str) -> String {
    let body = match kind {
        TypeDefKind::Record(r) => {
            let fields: String = r
                .fields
                .iter()
                .map(|f| format!("{0}: self.{0}.cross(), ", ident(&f.name)))
                .collect();
            format!("{b}::{rust} {{ {fields}}}")
        },
        TypeDefKind::Variant(v) => {
            let arms: String = v
                .cases
                .iter()
                .map(|c| {
                    let case = type_name(&c.name);
                    match c.ty {
                        Some(_) => {
                            format!("{a}::{rust}::{case}(v) => {b}::{rust}::{case}(v.cross()), ")
                        },
                        None => format!("{a}::{rust}::{case} => {b}::{rust}::{case}, "),
                    }
                })
                .collect();
            format!("match self {{ {arms}}}")
        },
        TypeDefKind::Enum(e) => {
            let arms: String = e
                .cases
                .iter()
                .map(|c| format!("{a}::{rust}::{0} => {b}::{rust}::{0}, ", type_name(&c.name)))
                .collect();
            format!("match self {{ {arms}}}")
        },
        _ => return String::new(),
    };
    format!(
        "            impl $crate::Cross<{b}::{rust}> for {a}::{rust} {{\n                \
         fn cross(self) -> {b}::{rust} {{ {body} }}\n            }}\n"
    )
}
