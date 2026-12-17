// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The sandbox every `mere:script` component host runs its guests in.
//!
//! * [`guarded_engine`] meters fuel and interrupts on epochs; [`Watchdog`] ticks the epoch.
//! * [`Budget`] is what one instance may spend. [`GuestStore`] enforces it and re-arms the
//!   fuel and the deadline before every call.
//! * [`Floor`] is the WASI a std guest is linked. Neither floor has sockets, files,
//!   arguments, environment or stdio. [`Floor::Pure`] also takes away real time and entropy:
//!   its clock reads the tick the host sets, its randomness is seeded, and it cannot wait.
//! * `log` (bounded) and `caps` are implemented once, on [`Guest`]. A host maps its own
//!   world's onto them with bindgen's `with`.
//!
//! Fuel and the epoch stop guest code that runs too long. Neither stops a guest parked in a
//! host call, so [`GuestStore::run`] also bounds the wait.

mod budget;
mod engine;
mod floor;
mod guest;
mod wait;

mod bindings {
    wasmtime::component::bindgen!({
        path: "../wit",
        inline: "
            package mere:sandbox;
            world shared {
                import mere:script/log@0.1.0;
                import mere:script/caps@0.1.0;
            }
        ",
    });
}

pub use bindings::mere::script::{caps, log};
pub use budget::Budget;
pub use engine::{
    MAX_COMPONENT_BYTES, WATCHDOG_TICK, Watchdog, compile, engine_config, guarded_engine, watchdog,
};
pub use floor::{Floor, link_wasi, offers};
pub use guest::{Guest, GuestStore, link_caps, link_log};
pub use wait::{Waits, block_on, pause};
pub use wasmtime;
