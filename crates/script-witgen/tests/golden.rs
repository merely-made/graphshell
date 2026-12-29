use std::path::Path;
use wit_bindgen_core::wit_parser::Resolve;

mod support;

#[test]
fn conformance_bindings_are_current() {
    let wire = Path::new(env!("CARGO_MANIFEST_DIR")).join("../script-wire/tests");
    let mut resolve = Resolve::default();
    let pkg = resolve.push_file(wire.join("wit/conformance.wit")).unwrap();
    let generated = support::with_adapters(&resolve, resolve.packages[pkg].interfaces["values"])
        .expect("the conformance interface binds");
    let generated = format!(
        "// Generated from tests/wit/conformance.wit by the golden test. Do not edit.\n{generated}"
    );
    let golden = wire.join("generated/conformance.rs");
    if std::env::var_os("SCRIPT_WITGEN_BLESS").is_some() {
        std::fs::write(&golden, &generated).unwrap();
        return;
    }
    let current = std::fs::read_to_string(&golden).unwrap_or_default();
    assert!(
        current.replace("\r\n", "\n") == generated,
        "{} is stale; rerun with SCRIPT_WITGEN_BLESS=1",
        golden.display()
    );
}
