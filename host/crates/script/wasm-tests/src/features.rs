use guest_sandbox::wasmtime::{Config, Engine, Result};

pub struct Feature {
    pub name: &'static str,
    turn_on: fn(&mut Config) -> &mut Config,
}

macro_rules! features {
    ($($name:literal => $method:ident),* $(,)?) => {
        pub const OPTIONAL: &[Feature] = &[
            $(Feature { name: $name, turn_on: |config| config.$method(true) }),*
        ];
    };
}

features! {
    "threads" => wasm_threads,
    "custom-page-sizes" => wasm_custom_page_sizes,
    "compact-imports" => wasm_compact_imports,
    "component-model-more-async-builtins" => wasm_component_model_more_async_builtins,
    "component-model-async-stackful" => wasm_component_model_async_stackful,
    "component-model-threading" => wasm_component_model_threading,
    "component-model-error-context" => wasm_component_model_error_context,
    "component-model-gc" => wasm_component_model_gc,
    "component-model-map" => wasm_component_model_map,
    "component-model-memory64" => wasm_component_model_memory64,
    "component-model-fixed-length-lists" => wasm_component_model_fixed_length_lists,
    "component-model-implements" => wasm_component_model_implements,
    "component-model-canonical-names" => wasm_component_model_canonical_names,
}

pub fn engine_with(features: &[&Feature]) -> Result<Engine> {
    let mut config = guest_sandbox::engine_config();
    config.consume_fuel(true).epoch_interruption(true);
    for feature in features {
        (feature.turn_on)(&mut config);
    }
    Engine::new(&config)
}
