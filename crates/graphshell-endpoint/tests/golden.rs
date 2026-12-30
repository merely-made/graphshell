//! Detect drift between the frozen oracle and the upstream native data shape.
use syn::Item;
use wit_bindgen_core::wit_parser::Resolve;

#[allow(dead_code)]
#[path = "../build/native.rs"]
mod native;

fn declarations(items: &mut Vec<Item>) {
    items.retain_mut(|item| match item {
        Item::Mod(module) if module.ident != "_rt" => {
            declarations(&mut module.content.as_mut().unwrap().1);
            true
        },
        // The oracle supplies its own flags and handle representations.
        Item::Struct(s) => !matches!(s.ident.to_string().as_str(), "Handle" | "Token" | "Perms"),
        Item::Enum(_) | Item::Type(_) => true,
        _ => false,
    });
}

#[test]
fn conformance_bindings_are_current() {
    let mut resolve = Resolve::default();
    let pkg = resolve
        .push_source("conformance.wit", include_str!("wit/conformance.wit"))
        .unwrap();
    let values = resolve.packages[pkg].interfaces["values"];
    let (_, mut current) = native::bindings(&mut resolve, &[values], false).unwrap();
    let mut frozen = syn::parse_file(include_str!("oracle/fixture.rs")).unwrap();
    declarations(&mut current.items);
    declarations(&mut frozen.items);
    assert_eq!(
        prettyplease::unparse(&current),
        prettyplease::unparse(&frozen)
    );
}
