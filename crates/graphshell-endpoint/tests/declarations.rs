//! Read the offline distribution, without instantiating a provider.
#[test]
fn declarations_resolve_in_the_distributed_wit() {
    let mut resolve = wit_parser::Resolve::default();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wit");
    let (pkg, _) = resolve.push_dir(&dir).unwrap();
    let package = &resolve.packages[pkg];
    let api = &resolve.interfaces[package.interfaces["projection-session"]];
    let values = &resolve.interfaces[package.interfaces["projections"]];
    let version = package.name.version.as_ref().unwrap();
    assert!(api.functions.contains_key("[method]session.intent"));
    assert!(values.types.contains_key("intent-result"));
    let inventory: serde_json::Value =
        serde_json::from_str(include_str!("../wit/declarations.json")).unwrap();
    let ops = inventory["declarations"].as_array().unwrap();
    assert_eq!(ops.len(), 3);
    for d in ops {
        let s = &d["signature"];
        assert_eq!(
            s["wit"],
            format!("mere:script/projection-session@{version}#session.intent")
        );
        assert_eq!(
            s["kind"]["Command"]["result"],
            format!("mere:script/projections@{version}#intent-result")
        );
    }
}
