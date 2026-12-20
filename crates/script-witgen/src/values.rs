use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use anyhow::{Result, bail};
use wit_parser::TypeDefKind;

use crate::{Gen, borrowed, ident, named, read};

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
    pub(crate) fn shape_attr(&self, container: Option<&str>) -> String {
        if !self.json {
            return String::new();
        }
        let container = container.map_or(String::new(), |c| format!("#[serde({c})]\n"));
        format!("#[derive(serde::Serialize, serde::Deserialize)]\n{container}")
    }

    pub(crate) fn name_attr(&self, name: &str) -> String {
        if self.json {
            format!("    #[serde(rename = \"{name}\")]\n")
        } else {
            String::new()
        }
    }
}
