//! The fixture and coverage tool use exactly the product data filter. Install
//! production adapters inside upstream's modules, keeping its aliases intact.
use anyhow::{Context, Result};
use heck::ToUpperCamelCase;
use syn::Item;
use wit_bindgen_core::{
    name_package_module,
    wit_parser::{InterfaceId, Resolve, TypeDefKind, WorldItem},
};
use wit_bindgen_rust::to_rust_ident;

#[allow(dead_code)]
#[path = "../../../graphshell-endpoint/build/native.rs"]
mod native;

pub fn with_adapters(source: &Resolve, service: InterfaceId) -> Result<String> {
    let mut resolve = source.clone();
    for (_, iface) in resolve.interfaces.iter_mut() {
        iface.functions.clear();
    }
    let (world, mut rust) =
        native::bindings(&mut resolve, &[service], false).map_err(|e| anyhow::anyhow!("{e}"))?;
    for item in resolve.worlds[world].imports.values() {
        let WorldItem::Interface { id, .. } = *item else {
            continue;
        };
        let iface = &resolve.interfaces[id];
        let package = iface.package.context("interface without a package")?;
        let mut scope = &mut rust.items;
        for name in [
            to_rust_ident(&resolve.packages[package].name.namespace),
            name_package_module(&resolve, package),
            to_rust_ident(iface.name.as_deref().context("unnamed interface")?),
        ] {
            scope = scope
                .iter_mut()
                .find_map(|item| match item {
                    Item::Mod(m) if m.ident == name => m.content.as_mut().map(|(_, items)| items),
                    _ => None,
                })
                .with_context(|| format!("missing upstream module {name}"))?;
        }
        // Flags are guest macros (already filtered). Replace only the guest
        // handle wrappers with the local opaque RPC handle representation.
        for (name, ty) in &iface.types {
            if matches!(resolve.types[*ty].kind, TypeDefKind::Resource) {
                let handle = name.to_upper_camel_case();
                scope.retain(|item| !matches!(item, Item::Struct(s) if s.ident == handle));
            }
        }
        let adapters = script_witgen::adapters(source, id, id == service)?;
        scope.extend(syn::parse_file(&format!("use script_wire::*;\n{adapters}"))?.items);
    }
    Ok(prettyplease::unparse(&rust))
}
