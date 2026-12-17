// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The parser and viewer component hosts (mod projects MP7).
//!
//! A parser mod takes the fetched bytes and their media type and returns inker's
//! `EngineDocument`; a viewer mod takes the graph and returns a scene and a vector sheet.
//! Both worlds are pure (`log` and `caps` only) and run on [`guest_sandbox`]'s pure floor.
//! The payloads are capped here, and a trap drops the instance (D20): a [`ParserHost`] or [`ViewerHost`] that returned a
//! trap says [`ParseFailure::Trapped`] or [`ViewFailure::Trapped`] and the caller discards it.
//!
//! [`ModKind`] names the three kinds of project (a project's `kind` in `mod.toml`), and
//! [`fixture`] holds the TOML fixture forms and runners for the parser and viewer worlds.

/// What a guest instance may use. [`Limits::default`] suits a pure world.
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

/// Most bytes of one view, in the component model's value encoding (the 1 MiB session cap).
pub const MAX_PAYLOAD_BYTES: usize = 1024 * 1024;
/// Most bytes a parser is handed, and most bytes of the document it returns (the smolweb
/// packs' reply cap).
pub const MAX_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;
/// Most diagnostics kept from one parse; a guest that emits more is told so in the last one.
pub const MAX_DIAGNOSTICS: usize = 256;
/// Compile the bytes a host read, once they match the install record (D4), and link a pure
/// world's imports: the WASI floor, `log` and `caps`. No record pins nothing.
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

/// A store for one instance.
pub(crate) fn new_store(
    engine: &Engine,
    granted: Vec<String>,
    limits: Limits,
) -> wasmtime::Result<GuestStore<()>> {
    GuestStore::new(engine, Floor::Pure, limits, granted, ())
}

/// What a trap says went wrong: the root cause's first line (`wasm trap: wasm `unreachable`
/// instruction executed`, `wasm trap: interrupt`), not the "error while executing at wasm
/// backtrace" header wasmtime puts first. The backtrace stays out of the status.
pub(crate) fn first_line(trap: &wasmtime::Error) -> String {
    let cause = trap.root_cause().to_string();
    cause.lines().next().filter(|line| !line.is_empty()).unwrap_or("trap").to_string()
}
