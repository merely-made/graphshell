// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Conversions between two generators' types for one interface.

use std::path::Path;

use anyhow::Result;
use wit_parser::TypeDefKind;

use crate::{ident, named, read, type_name};

/// Generate `cross_<interface>!`, which implements `script_wire::Cross` both ways between
/// this generator's types for `interface` and another generator's: wit-bindgen's in a
/// guest, Wasmtime's in a host. Its argument is the module holding theirs. `home` is the
/// path of ours as a macro sees it, such as `$crate::values::scenes`; that module must
/// export `script_wire::Cross`.
pub fn generate_cross(wit: &Path, interface: &str, home: &str) -> Result<String> {
    let (resolve, package) = read(wit)?;
    let id = named(&resolve, package, interface)?;
    let mut out = format!(
        "#[macro_export]\nmacro_rules! cross_{} {{\n    ($theirs:path) => {{\n        \
         const _: () = {{\n            use $theirs as t;\n            use {home} as w;\n            \
         use {home}::Cross as _;\n",
        ident(interface)
    );
    for (name, &ty) in &resolve.interfaces[id].types {
        for (a, b) in [("w", "t"), ("t", "w")] {
            out.push_str(&crossing(&resolve.types[ty].kind, &type_name(name), a, b, home));
        }
    }
    out.push_str("        };\n    };\n}\n");
    Ok(out)
}

/// One type's `Cross` from module `a` to module `b`; nothing for an alias or a resource.
fn crossing(kind: &TypeDefKind, rust: &str, a: &str, b: &str, home: &str) -> String {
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
                        Some(_) => format!("{a}::{rust}::{case}(v) => {b}::{rust}::{case}(v.cross()), "),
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
        "            impl {home}::Cross<{b}::{rust}> for {a}::{rust} {{\n                \
         fn cross(self) -> {b}::{rust} {{ {body} }}\n            }}\n"
    )
}
