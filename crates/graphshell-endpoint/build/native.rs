//! Build policy for Graphshell's native data and the settings owner.
//! The upstream Rust backend owns every declaration, including aliases.
use std::path::Path;

use syn::Item;
use wit_bindgen_core::{
    Files, WorldGenerator,
    wit_parser::{InterfaceId, Resolve, TypeDefKind, WorldId},
};
use wit_bindgen_rust::Opts;

pub fn write(wit: &Path, interfaces: &[&str], json: bool) -> (Resolve, Vec<InterfaceId>) {
    let mut resolve = Resolve::default();
    let package = resolve.push_file(wit).expect("resolve contract package");
    let ids: Vec<_> = interfaces
        .iter()
        .map(|name| resolve.packages[package].interfaces[*name])
        .collect();
    let (_, file) = bindings(&mut resolve, &ids, json).expect("generate native values");
    let out = std::env::var_os("OUT_DIR").expect("Cargo build output");
    std::fs::write(
        Path::new(&out).join("values.rs"),
        prettyplease::unparse(&file),
    )
    .unwrap();
    (resolve, ids)
}

// The conformance and corpus tests run this same filter over a private resolve.
pub fn bindings(
    resolve: &mut Resolve,
    interfaces: &[InterfaceId],
    json: bool,
) -> Result<(WorldId, syn::File), Box<dyn std::error::Error>> {
    let mut opts = Opts {
        generate_unused_types: true,
        generate_all: true,
        disable_custom_section_link_helpers: true,
        additional_derive_attributes: vec!["PartialEq".into()],
        ..Opts::default()
    };
    if json {
        opts.additional_derive_attributes
            .extend(["serde::Serialize".into(), "serde::Deserialize".into()]);
    }

    // An import-only view in this build's private resolver, never a published
    // world. In particular a settings consumer need not bind a projection.
    let mut view = String::from("package graphshell:bindings; world native-values {");
    for &id in interfaces {
        let interface = resolve.id_of(id).expect("named interface");
        view.push_str(&format!(" import {interface};"));
        resolve.interfaces[id].functions.clear();
        for (name, &ty) in &resolve.interfaces[id].types {
            let attr = match resolve.types[ty].kind {
                TypeDefKind::Record(_) if json => r#"#[serde(rename_all = "camelCase")]"#,
                TypeDefKind::Variant(_) if json => {
                    r#"#[serde(tag = "tag", content = "val", rename_all = "kebab-case")]"#
                },
                TypeDefKind::Enum(_) if json => {
                    r#"#[derive(Hash)] #[serde(rename_all = "kebab-case")]"#
                },
                TypeDefKind::Enum(_) => "#[derive(Hash)]",
                _ => continue,
            };
            opts.additional_type_attributes
                .push((format!("{interface}/{name}"), attr.into()));
        }
    }
    view.push_str(" }");
    let package = resolve.push_source("native.wit", &view)?;
    let world = resolve.select_world(&[package], Some("native-values"))?;
    let mut files = Files::default();
    opts.build().generate(resolve, world, &mut files)?;
    let (_, src) = files.iter().next().expect("upstream Rust bindings");
    let mut file = syn::parse_file(std::str::from_utf8(src)?)?;
    data_only(&mut file.items);
    Ok((world, file))
}

// Even an import-only world comes with an ABI section and enum lifting.
// Select whole items. Never reconstruct a record, case, field or type.
fn data_only(items: &mut Vec<Item>) {
    items.retain_mut(|item| match item {
        Item::Mod(module) => {
            let (_, items) = module.content.as_mut().expect("inline bindgen module");
            if module.ident == "_rt" {
                // Keep alloc imports for String and Vec, never guest resource machinery.
                items.retain(|i| matches!(i, Item::Use(_) | Item::ExternCrate(_)));
            } else {
                data_only(items);
            }
            true
        },
        Item::Type(_) | Item::Struct(_) | Item::Enum(_) | Item::Use(_) | Item::ExternCrate(_) => {
            true
        },
        Item::Impl(imp) => imp.trait_.is_some() && imp.unsafety.is_none(),
        _ => false,
    });
}
