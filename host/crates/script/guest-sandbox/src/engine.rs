// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The engine guests compile for, and the thread that ticks its epoch.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use wasmtime::component::Component;
use wasmtime::{Config, Engine};

/// The Pulley target for this machine's pointer width.
#[cfg(all(feature = "pulley", target_pointer_width = "64"))]
const PULLEY_TARGET: &str = "pulley64";
#[cfg(all(feature = "pulley", target_pointer_width = "32"))]
const PULLEY_TARGET: &str = "pulley32";

/// Most bytes a guest component may be (the capsule cap).
pub const MAX_COMPONENT_BYTES: usize = 16 * 1024 * 1024;

/// How often a watchdog ticks; [`crate::Budget::epoch_deadline_ticks`] counts these.
pub const WATCHDOG_TICK: Duration = Duration::from_millis(5);

/// The configuration every engine starts from: Wasmtime's compiler, or, with the `pulley`
/// feature, its interpreter.
///
/// # Panics
///
/// Never in a build whose `pulley` feature reached Wasmtime.
#[must_use]
pub fn engine_config() -> Config {
    #[allow(unused_mut)]
    let mut config = Config::new();
    #[cfg(feature = "pulley")]
    config
        .target(PULLEY_TARGET)
        .expect("the pulley feature builds Wasmtime's Pulley target");
    config
}

/// The engine a [`crate::GuestStore`] needs: fuel metered, epochs interrupting.
///
/// # Errors
///
/// Wasmtime's, when the configuration does not suit this machine.
pub fn guarded_engine() -> wasmtime::Result<Engine> {
    let mut config = engine_config();
    config.consume_fuel(true).epoch_interruption(true);
    Engine::new(&config)
}

/// Compile a component from the exact bytes a host read and checked.
///
/// # Errors
///
/// The bytes are over [`MAX_COMPONENT_BYTES`] or are not a component.
pub fn compile(engine: &Engine, bytes: &[u8]) -> wasmtime::Result<Component> {
    if bytes.len() > MAX_COMPONENT_BYTES {
        wasmtime::bail!("component exceeds {MAX_COMPONENT_BYTES} bytes");
    }
    Component::from_binary(engine, bytes)
}

/// Bumps an engine's epoch on a fixed tick so a deadline is actually reached.
/// Stops and joins on drop, so a run can never leak the thread.
pub struct Watchdog {
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Watchdog {
    #[must_use]
    pub fn start(engine: Engine, tick: Duration) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let watch_stop = stop.clone();
        let handle = std::thread::spawn(move || {
            while !watch_stop.load(Ordering::Relaxed) {
                std::thread::sleep(tick);
                engine.increment_epoch();
            }
        });
        Self {
            stop,
            handle: Some(handle),
        }
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Start a watchdog over `engine` on [`WATCHDOG_TICK`].
#[must_use]
pub fn watchdog(engine: &Engine) -> Watchdog {
    Watchdog::start(engine.clone(), WATCHDOG_TICK)
}
