// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The projection session over `mere:script`'s WIT interface (capability
//! door C0, D13-D19; wasm components D1). This is what an N1 channel carries
//! for every provider, native or component.
//!
//! [`bindings`] is script-witgen's output for the interface, over the types in
//! [`crate::values::projections`]. [`WitCarrier`] is a chirograph `Carrier`
//! over any [`SessionCalls`]: the generated client natively ([`Calls`]), or a
//! component's imports. [`WitServer`] serves a complete endpoint through the
//! generated handler, rechecking the session's authority on every call through
//! its [`SessionGate`]; [`serve`] runs it on one channel and closes every
//! session that channel opened when it ends.
//!
//! A keyframe or a diff crosses sealed in chirograph's envelope, because its
//! digest is over its bytes. Everything else crosses as a typed value.

#[allow(clippy::all, dead_code, unused, missing_docs)]
pub mod bindings {
    use script_wire::*;
    include!(concat!(env!("OUT_DIR"), "/projection_session.rs"));
}

mod carrier;
mod client;
mod guest;
mod server;
#[cfg(feature = "wit-testkit")]
pub mod testkit;
mod timer;

pub use crate::values::projections::{Failure, Notice};
pub use carrier::{SessionCalls, WitCarrier};
pub use client::Calls;
pub use server::{SessionGate, WitServer, serve};

use script_wire::Wire;

use crate::values::Convert;

/// The largest argument or reply, in the component model's value encoding: the browser
/// carrier's native-message cap, the tightest carrier's (D13). Both sides check it.
pub const MAX_VALUE: usize = 1024 * 1024;

/// The largest frame a channel carries: one capped value and its call.
pub const MAX_FRAME: usize = MAX_VALUE + 4096;

/// `value`, unless it is over the cap.
fn capped<T: Wire>(value: T) -> Result<T, Failure> {
    match script_wire::size(&value) {
        size if size > MAX_VALUE => Err(Failure::TooLarge(size as u64)),
        _ => Ok(value),
    }
}

/// `value` as another type, its broken rule a malformed value.
fn convert<T>(value: impl Convert<T>) -> Result<T, Failure> {
    value.convert().map_err(Failure::Malformed)
}
