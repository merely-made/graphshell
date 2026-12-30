#[cfg(feature = "cross")]
#[path = "../../../../crates/graphshell-endpoint/build/cross.rs"]
mod cross;
#[cfg(feature = "wrpc")]
#[path = "../../../../crates/graphshell-endpoint/build/rpc.rs"]
mod rpc;

#[path = "../../../../crates/graphshell-endpoint/build/native.rs"]
mod native;

fn main() {
    let wit_dir = std::env::var("DEP_GRAPHSHELL_ENDPOINT_WIT")
        .expect("graphshell-endpoint's build metadata names its wit directory");
    let wit = std::path::Path::new(&wit_dir).join("world.wit");
    println!("cargo::rerun-if-changed={}", wit.display());
    let (_resolve, _ids) = native::write(&wit, &["settings"], false);
    #[cfg(feature = "cross")]
    {
        let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        let cross = cross::generate(&_resolve, _ids[0], "$crate::bindings");
        std::fs::write(out.join("cross.rs"), cross).unwrap();
    }
    #[cfg(feature = "wrpc")]
    rpc::bindings(&wit, "settings_rpc.rs", "settings-relay", |mut source| {
        source.push_str("\nworld settings-relay { import settings; export settings; }");
        source
    });
}
