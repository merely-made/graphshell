use wasmer::{Instance, Module, Store, imports};

pub fn run(bytes: &[u8]) -> Result<i32, String> {
    let step = |what: &str, e: &dyn std::fmt::Display| format!("{what}: {e}");
    let mut store = Store::default();
    let module = Module::new(&store, bytes).map_err(|e| step("compile", &e))?;
    let instance =
        Instance::new(&mut store, &module, &imports! {}).map_err(|e| step("instantiate", &e))?;
    let run = instance
        .exports
        .get_typed_function::<(), i32>(&store, "run")
        .map_err(|e| step("find run", &e))?;
    run.call(&mut store).map_err(|e| step("call run", &e))
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn run_module(bytes: &[u8]) -> Result<i32, String> {
    run(bytes)
}
