#[path = "../../../../crates/graphshell-endpoint/build/native.rs"]
mod native;

fn main() {
    let wit_dir = std::env::var("DEP_GRAPHSHELL_ENDPOINT_WIT")
        .expect("graphshell-endpoint's build metadata names its wit directory");
    let wit = std::path::Path::new(&wit_dir).join("world.wit");
    println!("cargo::rerun-if-changed={}", wit.display());
    native::write(&wit, &["settings"], false);
    #[cfg(any(feature = "rpc", feature = "cross"))]
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    #[cfg(feature = "rpc")]
    {
        let rpc = script_witgen::generate_rpc(&wit, "settings").expect("settings RPC");
        std::fs::write(out.join("settings.rs"), rpc).unwrap();
    }
    #[cfg(feature = "cross")]
    {
        let cross = script_witgen::generate_cross(&wit, "settings", "$crate::bindings")
            .expect("settings crosses");
        std::fs::write(out.join("cross.rs"), cross).unwrap();
    }
}
