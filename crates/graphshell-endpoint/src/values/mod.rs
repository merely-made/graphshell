// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The values a component and its host exchange, as `wit/world.wit` types them (wasm
//! components D1).
//!
//! [`scenes`], [`scores`], [`sheets`], [`projections`], [`block_adapter`] and [`viewer`]
//! are script-witgen's types for those interfaces. [`Convert`] takes them to and from sceno's, vector-sheet's and
//! chirograph's own types. Each interface also has a macro, such as
//! [`cross_scenes!`](crate::cross_scenes), that converts ours to another generator's:
//! invoke it once in a guest or a host, on the module its bindings put the interface in.

#[allow(clippy::all, dead_code, unused, missing_docs)]
mod bound {
    use script_wire::*;
    include!(concat!(env!("OUT_DIR"), "/values.rs"));
}

mod convert;
mod projection;
mod scene;
mod score;
mod sheet;

pub use bound::{block_adapter, projections, scenes, scores, sheets, viewer};
pub use convert::Convert;
pub use script_wire::{Cross, size};

include!(concat!(env!("OUT_DIR"), "/cross.rs"));
