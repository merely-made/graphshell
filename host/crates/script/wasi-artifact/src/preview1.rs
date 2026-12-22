use crate::{Adapter, Error, Hash, HashFn};
use wasi_preview1_component_adapter_provider::{
    WASI_SNAPSHOT_PREVIEW1_ADAPTER_NAME as PREVIEW1,
    WASI_SNAPSHOT_PREVIEW1_COMMAND_ADAPTER as COMMAND,
};
use wasmparser::types::{EntityType, TypesRef};
use wasmparser::{CompositeInnerType, FuncType, Parser, Payload, Validator};
use wit_component::ComponentEncoder;

fn signature<'a>(types: TypesRef<'a>, item: EntityType) -> Option<&'a FuncType> {
    let (EntityType::Func(id) | EntityType::FuncExact(id)) = item else {
        return None;
    };
    match &types.get(id)?.composite_type.inner {
        CompositeInnerType::Func(sig) => Some(sig),
        _ => None,
    }
}

// Match the adapter's real ABI, excluding its internal reset/realloc and test helpers.
fn preview1_name(name: &str) -> bool {
    matches!(name, "random_get" | "sched_yield" | "poll_oneoff")
        || [
            "args_", "environ_", "clock_", "fd_", "path_", "proc_", "sock_",
        ]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

fn check_command(input: &[u8]) -> Result<(), Error> {
    let module = Validator::new().validate_all(input)?;
    let types = module.as_ref();
    let mut has_start = false;
    for (name, item) in types.core_exports().into_iter().flatten() {
        match name {
            "_initialize" => {
                return Err(Error(
                    "Preview 1 reactor: _initialize is not a command entry".into(),
                ));
            },
            "_start" => {
                has_start = signature(types, item)
                    .is_some_and(|sig| sig.params().is_empty() && sig.results().is_empty());
            },
            _ => {},
        }
    }
    if !has_start {
        return Err(Error(
            "Preview 1 commands must export _start: () -> ()".into(),
        ));
    }

    let adapter = Validator::new().validate_all(COMMAND)?;
    let abi = adapter.as_ref();
    let mut found = false;
    for (module, name, item) in types.core_imports().into_iter().flatten() {
        let expected = abi
            .core_exports()
            .into_iter()
            .flatten()
            .find(|(export, _)| *export == name)
            .and_then(|(_, item)| signature(abi, item));
        if module != PREVIEW1
            || !preview1_name(name)
            || expected.is_none()
            || signature(types, item) != expected
        {
            return Err(Error(format!(
                "Unsupported Preview 1 import or signature: {module}.{name}"
            )));
        }
        found = true;
    }
    if !found {
        return Err(Error("Core module has no WASI Preview 1 imports".into()));
    }
    Ok(())
}

pub(crate) fn adapter_digest(func: HashFn) -> Hash {
    Hash::digest(func, COMMAND)
}

fn adapter_identity() -> Result<Adapter, Error> {
    for payload in Parser::new(0).parse_all(COMMAND) {
        if let Payload::ExportSection(exports) = payload? {
            for export in exports {
                if let Some(version) = export?
                    .name
                    .strip_prefix("wasi:cli/run@")
                    .and_then(|name| name.strip_suffix("#run"))
                {
                    return Ok(Adapter {
                        name: "wasi_snapshot_preview1.command.wasm",
                        version,
                        digest: adapter_digest(HashFn::Sha256),
                    });
                }
            }
        }
    }
    Err(Error(
        "The Preview 1 adapter does not identify its WASI command ABI".into(),
    ))
}

pub(crate) fn adapt(input: &[u8]) -> Result<(Vec<u8>, Adapter), Error> {
    check_command(input)?;
    let adapter = adapter_identity()?;
    let mut encoder = ComponentEncoder::default();
    let bytes = encoder
        .module(input)
        .and_then(|encoder| encoder.adapter(PREVIEW1, COMMAND))
        .and_then(|encoder| encoder.validate(true).encode())
        .map_err(|e| Error(format!("Cannot adapt Preview 1 command: {e:#}")))?;
    Ok((bytes, adapter))
}
