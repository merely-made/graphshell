fn main() {
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") {
        return;
    }
    // Upstream declares these custom-platform functions as ordinary C
    // symbols. Allow precisely these two unresolved imports, not arbitrary
    // missing Wasmtime platform support.
    let imports = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("fibers.txt");
    std::fs::write(&imports, "wasmtime_fiber_init\nwasmtime_fiber_switch\n").unwrap();
    println!(
        "cargo:rustc-link-arg=--allow-undefined-file={}",
        imports.display()
    );
    // JSPI saves the engine stack; the Rust linear-memory stack is separate.
    println!("cargo:rustc-link-arg=--export=__stack_pointer");
}
