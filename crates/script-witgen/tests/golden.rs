use std::path::Path;

#[test]
fn conformance_bindings_are_current() {
    let wire = Path::new(env!("CARGO_MANIFEST_DIR")).join("../script-wire/tests");
    let generated = script_witgen::generate(&wire.join("wit/conformance.wit"), "values")
        .expect("the conformance interface binds");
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
