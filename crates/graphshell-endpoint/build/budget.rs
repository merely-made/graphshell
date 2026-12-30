//! Postcard width equivalence is a property of a subset of WIT, not Serde.
use std::collections::HashSet;
use wit_bindgen_core::wit_parser::{InterfaceId, Resolve, Type, TypeDefKind as K, TypeId};

pub fn check(resolve: &Resolve, interfaces: &[InterfaceId]) {
    let mut seen = HashSet::new();
    for &id in interfaces {
        for &ty in resolve.interfaces[id].types.values() {
            visit(resolve, &mut seen, Type::Id(ty));
        }
    }
}

fn visit(resolve: &Resolve, seen: &mut HashSet<TypeId>, ty: Type) {
    let id = match ty {
        Type::Id(id) => id,
        Type::U8
        | Type::U16
        | Type::U32
        | Type::U64
        | Type::S8
        | Type::S16
        | Type::S32
        | Type::S64
        | Type::F32
        | Type::F64
        | Type::Bool
        | Type::String => return,
        other => panic!("unqualified native byte budget for {other:?}"),
    };
    if !seen.insert(id) {
        return;
    }
    let mut nested = |ty| visit(resolve, seen, ty);
    match &resolve.types[id].kind {
        K::Record(r) => r.fields.iter().for_each(|f| nested(f.ty)),
        K::Tuple(t) => t.types.iter().copied().for_each(nested),
        K::Variant(v) => v.cases.iter().filter_map(|c| c.ty).for_each(nested),
        K::Enum(_) => {},
        K::Type(t) | K::List(t) | K::Option(t) => nested(*t),
        K::Result(r) => r.ok.into_iter().chain(r.err).for_each(nested),
        other => panic!("unqualified native byte budget for {other:?}"),
    }
}
