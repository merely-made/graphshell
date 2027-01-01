#[cfg(feature = "value-size")]
#[path = "build/budget.rs"]
mod budget;
#[cfg(feature = "value-cross")]
#[path = "build/cross.rs"]
mod cross;
#[cfg(feature = "wrpc")]
#[path = "build/rpc.rs"]
mod rpc;

#[cfg(feature = "values")]
#[path = "build/native.rs"]
mod native;

fn main() {
    let wit_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wit");
    println!("cargo::metadata=wit={}", wit_dir.display());
    let authoring = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("authoring-wit");
    println!("cargo::metadata=authoring_wit={}", authoring.display());
    println!("cargo::rerun-if-changed={}", authoring.display());
    let joint = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("joint-authoring-wit");
    println!("cargo::metadata=joint_authoring_wit={}", joint.display());
    println!("cargo::rerun-if-changed={}", joint.display());
    println!("cargo::rerun-if-changed={}", wit_dir.display());

    #[cfg(feature = "values")]
    {
        const VALUES: [&str; 6] = [
            "scenes",
            "scores",
            "sheets",
            "projections",
            "block-adapter",
            "viewer",
        ];
        let wit = wit_dir.join("world.wit");
        println!("cargo::rerun-if-changed={}", wit.display());
        let (_resolve, _ids) = native::write(&wit, &VALUES, true);
        #[cfg(feature = "value-size")]
        budget::check(&_resolve, &_ids);
        #[cfg(feature = "value-cross")]
        {
            let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
            let macros: String = VALUES
                .iter()
                .zip(_ids)
                .map(|(name, id)| {
                    let home = format!("$crate::values::{}", name.replace('-', "_"));
                    cross::generate(&_resolve, id, &home)
                })
                .collect();
            std::fs::write(out.join("cross.rs"), macros).unwrap();
        }
        #[cfg(feature = "wrpc")]
        {
            rpc::bindings(&wit, "projection_rpc.rs", "projection-relay", |source| {
                let package = "package mere:script@0.1.0;";
                let interface = "interface projection-session {";
                assert!(source.starts_with(package) && source.contains(interface));
                source.replacen(package, "package mere:script@0.1.0-lifecycle;", 1)
                    .replacen(interface, &format!("{interface}\n    release: func(held: own<session>) -> result<_, failure>;"), 1)
            });
            rpc::bindings(&wit, "data_rpc.rs", "data-comparison", |mut source| {
                source.push_str("\nworld data-comparison {");
                for name in VALUES {
                    source.push_str(&format!(" import {name};"));
                }
                source.push_str(" }");
                source
            });
        }
    }
}
