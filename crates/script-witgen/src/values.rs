// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Types alone: the values of several interfaces, for code that calls none of them.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use anyhow::{Result, bail};
use wit_parser::TypeDefKind;

use crate::{Gen, borrowed, ident, named, read};

/// Generate the types of several interfaces, each in a module of its name. List an
/// interface after those it borrows from.
///
/// The types also derive serde's traits, in the shape of the JavaScript objects jco makes
/// for the same WIT: camel-case fields, `{ tag, val }` variants, an enum as its name. JSON
/// has no exact 64-bit integer in JavaScript, so a value with one is not for that path.
pub fn generate_values(wit: &Path, interfaces: &[&str]) -> Result<String> {
    let (resolve, package) = read(wit)?;
    let mut elsewhere = BTreeMap::new();
    let mut out = String::new();
    for name in interfaces {
        let id = named(&resolve, package, name)?;
        let mut deps = Vec::new();
        borrowed(&resolve, id, &mut deps)?;
        if let Some(dep) = deps.iter().find(|dep| !elsewhere.contains_key(*dep)) {
            let dep = resolve.interfaces[*dep].name.as_deref().unwrap_or("anonymous");
            bail!("`{name}` borrows from `{dep}`, which is not listed before it");
        }
        for (ty, &id) in &resolve.interfaces[id].types {
            if matches!(resolve.types[id].kind, TypeDefKind::Flags(_) | TypeDefKind::Resource) {
                bail!("`{name}.{ty}` is not a plain value");
            }
        }
        let mut g = Gen {
            resolve: &resolve,
            top: id,
            current: id,
            elsewhere: &elsewhere,
            json: true,
            out: String::new(),
        };
        g.types()?;
        let module = ident(name);
        writeln!(
            out,
            "pub mod {module} {{\n    use super::*;\n    pub use script_wire::Cross;\n{}}}",
            g.out
        )?;
        elsewhere.insert(id, format!("super::{module}"));
    }
    Ok(out)
}

impl Gen<'_> {
    /// A type's serde derive, when its values have a JSON form.
    pub(crate) fn shape_attr(&self, container: Option<&str>) -> String {
        if !self.json {
            return String::new();
        }
        let container = container.map_or(String::new(), |c| format!("#[serde({c})]\n"));
        format!("#[derive(serde::Serialize, serde::Deserialize)]\n{container}")
    }

    /// A field's or a case's name in that form.
    pub(crate) fn name_attr(&self, name: &str) -> String {
        if self.json {
            format!("    #[serde(rename = \"{name}\")]\n")
        } else {
            String::new()
        }
    }
}
