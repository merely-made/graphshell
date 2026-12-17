// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The `block-guest` component host.
//!
//! A guest block adapter is a pure component: it imports only `log` and `caps` and exports
//! `block-adapter` (`describe`, `choices`, `apply`, `run`, `view`). Everything crosses the
//! boundary as copied values. This crate instantiates the world and exposes the five calls
//! with the WIT's own generated types; the pane's `BlockAdapter` wraps it. It knows no
//! adapter and no document.
//!
//! Containment is [`guest_sandbox`]'s, on its pure floor: the guest sees the host's tick and
//! seeded randomness. A misbehaving component traps; the host survives, and the caller
//! drops the instance.

use std::path::Path;

pub use guest_sandbox::{
    Budget, MAX_COMPONENT_BYTES, Watchdog, engine_config, guarded_engine, wasmtime, watchdog,
};
use guest_sandbox::{Floor, GuestStore};
use wasmtime::Engine;
use wasmtime::component::Linker;

wasmtime::component::bindgen!({
    // The shared `mere:script` contract (one WIT, many worlds).
    path: "../wit",
    world: "block-guest",
    exports: { default: async },
    imports: { default: async },
    with: {
        "mere:script/log": guest_sandbox::log,
        "mere:script/caps": guest_sandbox::caps,
    },
});

/// The generated value types of `block-adapter`, for callers to build and read.
pub use exports::mere::script::block_adapter as wit;

#[cfg(feature = "test-support")]
pub mod test_support;

/// Most bytes of one view payload (the projection session's 1 MiB cap).
pub const MAX_PAYLOAD_BYTES: usize = 1024 * 1024;

/// One live `block-guest` instance. Every call gets a fresh [`Budget`], so a turn that
/// spins traps instead of hanging the pane. Keep a [`Watchdog`] running on the engine.
pub struct BlockGuestHost {
    store: GuestStore<()>,
    bindings: BlockGuest,
}

impl BlockGuestHost {
    /// Instantiate a component from the exact bytes supplied: a host reads and verifies a
    /// body once, then passes those same bytes here. `granted` is what `caps.granted()`
    /// reports to the guest. The world is pure, so its clock is the host's tick.
    pub fn attach_bytes_blocking(
        engine: &Engine,
        bytes: &[u8],
        granted: Vec<String>,
        budget: Budget,
    ) -> wasmtime::Result<Self> {
        let component = guest_sandbox::compile(engine, bytes)?;
        let mut linker = Linker::new(engine);
        guest_sandbox::link_wasi(&mut linker, Floor::Pure)?;
        guest_sandbox::link_log(&mut linker)?;
        guest_sandbox::link_caps(&mut linker)?;
        let mut store = GuestStore::new(engine, Floor::Pure, budget, granted, ())?;
        let bindings =
            store.run(|store| BlockGuest::instantiate_async(store, &component, &linker))?;
        Ok(Self { store, bindings })
    }

    pub fn attach_path_blocking(
        engine: &Engine,
        path: &Path,
        granted: Vec<String>,
        budget: Budget,
    ) -> wasmtime::Result<Self> {
        let bytes = std::fs::read(path)?;
        Self::attach_bytes_blocking(engine, &bytes, granted, budget)
    }

    /// Set the clock the guest reads: the pane's frame tick.
    pub fn set_tick(&mut self, at: std::time::Duration) {
        self.store.set_tick(at);
    }

    /// The guest's captured `log` output, oldest first.
    pub fn logs(&self) -> &[String] {
        self.store.logs()
    }

    pub fn describe(&mut self) -> wasmtime::Result<wit::Claim> {
        let adapter = self.bindings.mere_script_block_adapter();
        self.store.run(|store| adapter.call_describe(store))
    }

    pub fn rows(&mut self, block: &wit::Block) -> wasmtime::Result<Result<Vec<wit::Row>, String>> {
        let adapter = self.bindings.mere_script_block_adapter();
        self.store.run(|store| adapter.call_rows(store, block))
    }

    pub fn choices(
        &mut self,
        block: &wit::Block,
        command: &str,
    ) -> wasmtime::Result<Result<Vec<wit::Change>, String>> {
        let adapter = self.bindings.mere_script_block_adapter();
        self.store.run(|store| adapter.call_choices(store, block, command))
    }

    pub fn apply(
        &mut self,
        block: &wit::Block,
        command: &str,
        changes: &[wit::Change],
    ) -> wasmtime::Result<Result<Vec<wit::Attr>, String>> {
        let adapter = self.bindings.mere_script_block_adapter();
        self.store.run(|store| adapter.call_apply(store, block, command, changes))
    }

    pub fn run(
        &mut self,
        block: &wit::Block,
        command: &str,
        arg: &str,
    ) -> wasmtime::Result<Result<wit::RunResult, String>> {
        let adapter = self.bindings.mere_script_block_adapter();
        self.store.run(|store| adapter.call_run(store, block, command, arg))
    }

    /// A view. The two payloads are bounded here before the caller decodes them.
    pub fn view(
        &mut self,
        block: &wit::Block,
        ask: &wit::ViewAsk,
    ) -> wasmtime::Result<Result<wit::ViewResult, String>> {
        let adapter = self.bindings.mere_script_block_adapter();
        let result = self.store.run(|store| adapter.call_view(store, block, ask))?;
        Ok(result.and_then(|view| {
            if view.scene.len() > MAX_PAYLOAD_BYTES || view.sheet.len() > MAX_PAYLOAD_BYTES {
                Err("The block adapter returned a view over the 1 MiB payload cap".to_string())
            } else {
                Ok(view)
            }
        }))
    }
}
