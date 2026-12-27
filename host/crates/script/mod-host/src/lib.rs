pub use guest_sandbox::Budget as Limits;
pub use guest_sandbox::{
    MAX_COMPONENT_BYTES, WATCHDOG_TICK, Watchdog, engine_config, guarded_engine, wasmtime, watchdog,
};
use guest_sandbox::{Floor, Guest, GuestStore};
use wasmtime::Engine;
use wasmtime::component::{Component, Linker};

pub mod fixture;
mod kind;
pub mod parser;
#[cfg(feature = "test-support")]
pub mod test_support;
pub mod viewer;

pub use kind::{ModKind, normalize_media_type};
pub use parser::{Diagnostic, ParseContext, ParseFailure, ParsedDocument, ParserHost, Severity};
pub use viewer::{ViewFailure, ViewedScene, ViewerHost};

pub const MAX_PAYLOAD_BYTES: usize = 1024 * 1024;
pub const MAX_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_DIAGNOSTICS: usize = 256;
pub(crate) fn admit(
    engine: &Engine,
    bytes: &[u8],
    record: Option<&document_host::mod_loader::InstallRecord>,
) -> wasmtime::Result<(Component, Linker<Guest<()>>)> {
    if let Some(record) = record {
        record
            .verify_component(bytes)
            .map_err(|refusal| wasmtime::Error::msg(refusal.to_string()))?;
    }
    let component = guest_sandbox::compile(engine, bytes)?;
    let mut linker = Linker::new(engine);
    guest_sandbox::link_wasi(&mut linker, Floor::Pure)?;
    guest_sandbox::link_log(&mut linker)?;
    guest_sandbox::link_caps(&mut linker)?;
    Ok((component, linker))
}

pub(crate) fn new_store(
    engine: &Engine,
    granted: Vec<String>,
    limits: Limits,
) -> wasmtime::Result<GuestStore<()>> {
    GuestStore::new(engine, Floor::Pure, limits, granted, ())
}

pub(crate) fn first_line(trap: &wasmtime::Error) -> String {
    let cause = trap.root_cause().to_string();
    cause.lines().next().filter(|line| !line.is_empty()).unwrap_or("trap").to_string()
}
