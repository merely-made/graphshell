// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Lua command packs, registered and run (command packs CP2).
//!
//! [`PackRunner`] is the registry's [`document_host::LuaPackRuntime`]: it puts
//! an admitted pack's commands in the host's `CommandSet` and runs one through
//! `script-didge`. A run returns hest `Invocation`s, requests and never
//! execution, after each is checked against the pack's grants (D2, D3).
//! [`PackHost`] is an app's installed-pack list around them (Knot macro packs
//! D4), shared by Turnstone and Knot.

mod context;
mod host;
mod runner;

pub use context::{CONTEXT_VERSION, CommandContext, Focus};
pub use host::{Level, PACKS_DIR, PackHost, PackListing, PackRow, PackRun};
pub use runner::{PackLimits, PackRunner, Refusal};
/// The value a context carries, re-exported so a host builds one without
/// naming the script engine crate.
pub use script_engine_api::ScriptValue;

#[cfg(test)]
mod host_tests;
#[cfg(test)]
mod tests;
