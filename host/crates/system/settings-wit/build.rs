fn main() {
    let wit_dir = std::env::var("DEP_GRAPHSHELL_ENDPOINT_WIT")
        .expect("graphshell-endpoint's build metadata names its wit directory");
    let wit = std::path::Path::new(&wit_dir).join("world.wit");
    println!("cargo::rerun-if-changed={}", wit.display());
    let src = script_witgen::generate(&wit, "settings").expect("settings binds");
    let cross = script_witgen::generate_cross(&wit, "settings", "$crate::bindings")
        .expect("settings crosses");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("settings.rs"), src).unwrap();
    std::fs::write(out.join("cross.rs"), cross).unwrap();
}
