//! Private RPC views of the published WIT. Neither changes the portable world.
use std::path::Path;

pub fn bindings(wit: &Path, name: &str, world: &str, view: impl FnOnce(String) -> String) {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let source = view(std::fs::read_to_string(wit).unwrap());
    let path = out.join(name).with_extension("wit");
    std::fs::write(&path, source).unwrap();
    let bindings = format!(
        "wit_bindgen_wrpc::generate!({{path: {path:?}, world: {world:?}, generate_all, generate_unused_types: true}});"
    );
    std::fs::write(out.join(name), bindings).unwrap();
}
