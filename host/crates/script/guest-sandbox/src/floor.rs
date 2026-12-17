// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The WASI a guest's standard library is linked, without sockets.

use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use wasmtime::component::{HasData, Linker, Resource, ResourceTable};
use wasmtime_wasi::cli::{WasiCli, WasiCliView as _};
use wasmtime_wasi::clocks::{WasiClocks, WasiClocksView as _};
use wasmtime_wasi::filesystem::{WasiFilesystem, WasiFilesystemView as _};
use wasmtime_wasi::p2::DynPollable;
use wasmtime_wasi::p2::bindings::clocks::{monotonic_clock, wall_clock};
use wasmtime_wasi::p2::bindings::{cli, filesystem, random};
use wasmtime_wasi::random::{WasiRandom, WasiRandomView as _};
use wasmtime_wasi::{HostMonotonicClock, HostWallClock, WasiCtx, WasiCtxBuilder, WasiView as _};

use crate::Guest;

/// Which WASI a world gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Floor {
    /// The same inputs give the same answer: the clock is the host's tick, randomness is
    /// seeded, and waiting traps.
    Pure,
    /// The real clock and real randomness.
    Interactive,
}

/// The WASI interfaces both floors link, without versions.
const FLOOR: &[&str] = &[
    "wasi:cli/environment",
    "wasi:cli/exit",
    "wasi:cli/stderr",
    "wasi:cli/stdin",
    "wasi:cli/stdout",
    "wasi:cli/terminal-input",
    "wasi:cli/terminal-output",
    "wasi:cli/terminal-stderr",
    "wasi:cli/terminal-stdin",
    "wasi:cli/terminal-stdout",
    "wasi:clocks/monotonic-clock",
    "wasi:clocks/wall-clock",
    "wasi:filesystem/preopens",
    "wasi:filesystem/types",
    "wasi:io/error",
    "wasi:io/poll",
    "wasi:io/streams",
    "wasi:random/insecure",
    "wasi:random/insecure-seed",
    "wasi:random/random",
];

/// Whether the floor links the WASI interface `name` (without its version).
#[must_use]
pub fn offers(name: &str) -> bool {
    FLOOR.contains(&name)
}

struct Io;
impl HasData for Io {
    type Data<'a> = &'a mut ResourceTable;
}

/// Link the floor: the interfaces [`offers`] names.
///
/// # Errors
///
/// An interface is already linked.
pub fn link_wasi<T: Send + 'static>(
    l: &mut Linker<Guest<T>>,
    floor: Floor,
) -> wasmtime::Result<()> {
    use wasmtime_wasi_io::bindings::wasi::io::{error, poll, streams};
    error::add_to_linker::<_, Io>(l, |g| g.ctx().table)?;
    poll::add_to_linker::<_, Io>(l, |g| g.ctx().table)?;
    streams::add_to_linker::<_, Io>(l, |g| g.ctx().table)?;
    // The wall clock reads the context's, which is the tick under `Pure`.
    wall_clock::add_to_linker::<_, WasiClocks>(l, |g| g.clocks())?;
    match floor {
        Floor::Pure => monotonic_clock::add_to_linker::<_, TickClock>(l, |g| g.tick_clock())?,
        Floor::Interactive => monotonic_clock::add_to_linker::<_, WasiClocks>(l, |g| g.clocks())?,
    }
    random::random::add_to_linker::<_, WasiRandom>(l, |g| g.random())?;
    random::insecure::add_to_linker::<_, WasiRandom>(l, |g| g.random())?;
    random::insecure_seed::add_to_linker::<_, WasiRandom>(l, |g| g.random())?;
    filesystem::preopens::add_to_linker::<_, WasiFilesystem>(l, |g| g.filesystem())?;
    filesystem::types::add_to_linker::<_, WasiFilesystem>(l, |g| g.filesystem())?;
    cli::exit::add_to_linker::<_, WasiCli>(l, |g| g.cli())?;
    cli::environment::add_to_linker::<_, WasiCli>(l, |g| g.cli())?;
    cli::stdin::add_to_linker::<_, WasiCli>(l, |g| g.cli())?;
    cli::stdout::add_to_linker::<_, WasiCli>(l, |g| g.cli())?;
    cli::stderr::add_to_linker::<_, WasiCli>(l, |g| g.cli())?;
    cli::terminal_input::add_to_linker::<_, WasiCli>(l, |g| g.cli())?;
    cli::terminal_output::add_to_linker::<_, WasiCli>(l, |g| g.cli())?;
    cli::terminal_stdin::add_to_linker::<_, WasiCli>(l, |g| g.cli())?;
    cli::terminal_stdout::add_to_linker::<_, WasiCli>(l, |g| g.cli())?;
    cli::terminal_stderr::add_to_linker::<_, WasiCli>(l, |g| g.cli())?;
    Ok(())
}

/// A clock that moves only when the host sets it: the circuit or frame tick, in
/// nanoseconds. Zero until then.
#[derive(Clone, Default)]
pub(crate) struct TickClock(Arc<AtomicU64>);

impl TickClock {
    pub(crate) fn set(&self, at: Duration) {
        let nanos = u64::try_from(at.as_nanos()).unwrap_or(u64::MAX);
        self.0.store(nanos, Ordering::Relaxed);
    }

    fn nanos(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

impl HasData for TickClock {
    type Data<'a> = &'a mut TickClock;
}

impl HostWallClock for TickClock {
    fn resolution(&self) -> Duration {
        Duration::from_nanos(1)
    }
    fn now(&self) -> Duration {
        Duration::from_nanos(self.nanos())
    }
}

impl HostMonotonicClock for TickClock {
    fn resolution(&self) -> u64 {
        1
    }
    fn now(&self) -> u64 {
        self.nanos()
    }
}

const NO_WAITING: &str = "a pure guest cannot wait: its clock moves only between calls";

impl monotonic_clock::Host for TickClock {
    fn now(&mut self) -> wasmtime::Result<monotonic_clock::Instant> {
        Ok(self.nanos())
    }
    fn resolution(&mut self) -> wasmtime::Result<monotonic_clock::Duration> {
        Ok(1)
    }
    fn subscribe_instant(
        &mut self,
        _when: monotonic_clock::Instant,
    ) -> wasmtime::Result<Resource<DynPollable>> {
        Err(wasmtime::Error::msg(NO_WAITING))
    }
    fn subscribe_duration(
        &mut self,
        _when: monotonic_clock::Duration,
    ) -> wasmtime::Result<Resource<DynPollable>> {
        Err(wasmtime::Error::msg(NO_WAITING))
    }
}

/// A seeded generator (splitmix64): the same bytes for the same seed on every device.
struct Seeded(u64);

impl rand::TryRng for Seeded {
    type Error = Infallible;
    #[allow(clippy::cast_possible_truncation)]
    fn try_next_u32(&mut self) -> Result<u32, Infallible> {
        Ok(self.try_next_u64()? as u32)
    }
    fn try_next_u64(&mut self) -> Result<u64, Infallible> {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        Ok(z ^ (z >> 31))
    }
    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), Infallible> {
        for chunk in dest.chunks_mut(8) {
            let word = self.try_next_u64()?.to_le_bytes();
            chunk.copy_from_slice(&word[..chunk.len()]);
        }
        Ok(())
    }
}

/// The seed until the host sets one. Any fixed value serves: every device uses the same.
pub(crate) const SEED: u64 = 0x6d65_7265_0001;

/// The context behind a floor: no preopens, arguments, environment, network or stdio.
pub(crate) fn context(floor: Floor, clock: &TickClock, seed: u64) -> WasiCtx {
    let mut builder = WasiCtxBuilder::new();
    if floor == Floor::Pure {
        builder
            .wall_clock(clock.clone())
            .monotonic_clock(clock.clone())
            .secure_random(Seeded(seed))
            .insecure_random(Seeded(seed.wrapping_add(1)))
            .insecure_random_seed(u128::from(seed.wrapping_add(2)));
    }
    builder.build()
}
