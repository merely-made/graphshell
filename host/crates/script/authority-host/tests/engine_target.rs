#[test]
fn the_engine_is_pulley_exactly_when_the_feature_is_on() {
    let engine = wasmtime::Engine::new(&authority_host::engine_config()).unwrap();
    assert_eq!(engine.is_pulley(), cfg!(feature = "pulley"));
}
