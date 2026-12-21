use document_host::{Grant, World, check};

#[test]
fn preflight_matches_the_random_interfaces_linked_for_each_world() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("random.wat");
    let imports = [
        ("random", "get-random-u64", "u64"),
        ("insecure", "get-insecure-random-u64", "u64"),
        ("insecure-seed", "insecure-seed", "(tuple u64 u64)"),
    ];
    for (interface, function, result) in imports {
        let name = format!("wasi:random/{interface}");
        std::fs::write(
            &path,
            format!(
                r#"(component
                (import "{name}@0.2.0" (instance
                  (export "{function}" (func (result {result}))))))"#
            ),
        )
        .unwrap();
        for role in ["parser-guest", "viewer-guest", "document-core"] {
            let world = World {
                name: role.into(),
                exports: vec![],
            };
            let report = check(&path, &Grant::allow_all(), &world).unwrap();
            if role != "document-core" && interface == "random" {
                assert_eq!(report.unknown_imports, [name.as_str()], "{role}");
                assert!(!report.ok());
            } else {
                assert!(report.ok(), "{role}: {}", report.words());
            }
        }
    }
}
