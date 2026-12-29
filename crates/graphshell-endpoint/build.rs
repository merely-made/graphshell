#[cfg(feature = "values")]
#[path = "build/native.rs"]
mod native;

fn main() {
    let wit_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("wit");
    println!("cargo::metadata=wit={}", wit_dir.display());
    let authoring = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("authoring-wit");
    println!("cargo::metadata=authoring_wit={}", authoring.display());
    println!("cargo::rerun-if-changed={}", authoring.display());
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
        native::write(&wit, &VALUES, true);
        #[cfg(any(feature = "value-wire", feature = "value-cross"))]
        let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
        #[cfg(feature = "value-wire")]
        for name in VALUES {
            let codec = script_witgen::generate_wire(&wit, name).expect("value codec");
            std::fs::write(out.join(format!("{}.rs", name.replace('-', "_"))), codec).unwrap();
        }
        #[cfg(feature = "value-cross")]
        {
            let cross: String = VALUES
                .iter()
                .map(|name| {
                    let home = format!("$crate::values::{}", name.replace('-', "_"));
                    script_witgen::generate_cross(&wit, name, &home).expect("the values cross")
                })
                .collect();
            std::fs::write(out.join("cross.rs"), cross).unwrap();
        }

        #[cfg(feature = "wit")]
        {
            let bound = [("projections", "crate::values::projections")];
            let session = script_witgen::generate_with(&wit, "projection-session", &bound)
                .expect("projection-session binds");
            std::fs::write(out.join("projection_session.rs"), session).unwrap();
        }
    }
}
