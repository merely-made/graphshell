// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! One instance's store: the host's data inside the shared sandbox state.

use std::future::Future;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use wasmtime::component::{Accessor, HasSelf, Linker, ResourceTable};
use wasmtime::{Engine, Store, UpdateDeadline};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use crate::budget::Limiter;
use crate::floor::{SEED, TickClock, context};
use crate::{Budget, Floor, Waits, caps, log};

/// A guest's store data: what its host keeps, and the sandbox around it.
pub struct Guest<T> {
    /// The host's own state, behind its world's imports.
    pub data: T,
    logs: Vec<String>,
    granted: Vec<String>,
    wasi: WasiCtx,
    table: ResourceTable,
    clock: TickClock,
    limiter: Limiter,
    budget: Budget,
}

impl<T> Guest<T> {
    pub(crate) fn tick_clock(&mut self) -> &mut TickClock {
        &mut self.clock
    }
}

impl<T: Send> WasiView for Guest<T> {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        }
    }
}

impl<T> log::Host for Guest<T> {
    fn log(&mut self, message: String) {
        if self.logs.len() < self.budget.log_lines {
            self.logs
                .push(message.chars().take(self.budget.log_chars).collect());
        }
    }
}

impl<T> caps::Host for Guest<T> {
    fn granted(&mut self) -> Vec<String> {
        self.granted.clone()
    }
}

/// Link the bounded `log`.
///
/// # Errors
///
/// It is already linked.
pub fn link_log<T: Send + 'static>(linker: &mut Linker<Guest<T>>) -> wasmtime::Result<()> {
    log::add_to_linker::<_, HasSelf<Guest<T>>>(linker, |g| g)
}

/// Link `caps`, the guest's read-only window onto its grant.
///
/// # Errors
///
/// It is already linked.
pub fn link_caps<T: Send + 'static>(linker: &mut Linker<Guest<T>>) -> wasmtime::Result<()> {
    caps::add_to_linker::<_, HasSelf<Guest<T>>>(linker, |g| g)
}

struct Wake(Option<Waker>);

impl Drop for Wake {
    fn drop(&mut self) {
        if let Some(waker) = self.0.take() {
            waker.wake();
        }
    }
}

/// A store under a [`Budget`]. Every call runs through [`run`](Self::run), or through
/// [`armed`](Self::armed) for a caller with its own executor.
pub struct GuestStore<T: 'static> {
    store: Store<Guest<T>>,
    floor: Floor,
    waits: Waits,
    /// Who to wake once another call has run, which may have taken their wakeup.
    parked: Option<Waker>,
}

impl<T: Send + 'static> GuestStore<T> {
    /// A store on `engine`. `granted` is what `caps.granted()` reports.
    ///
    /// # Errors
    ///
    /// `engine` does not meter fuel: it must come from [`crate::guarded_engine`].
    pub fn new(
        engine: &Engine,
        floor: Floor,
        budget: Budget,
        granted: Vec<String>,
        data: T,
    ) -> wasmtime::Result<Self> {
        let clock = TickClock::default();
        let guest = Guest {
            data,
            logs: Vec::new(),
            granted,
            wasi: context(floor, &clock, SEED),
            table: ResourceTable::new(),
            clock,
            limiter: Limiter::new(budget),
            budget,
        };
        let mut store = Store::new(engine, guest);
        store.limiter(|g| &mut g.limiter);
        store.set_hostcall_fuel(budget.transfer_bytes);
        store.set_fuel(budget.fuel)?;
        store.set_epoch_deadline(budget.epoch_deadline_ticks);
        let waits = Waits::default();
        let owed = waits.clone();
        store.epoch_deadline_callback(move |_| {
            Ok(match owed.take_ticks() {
                0 => UpdateDeadline::Interrupt,
                ticks => UpdateDeadline::Continue(ticks),
            })
        });
        Ok(Self {
            store,
            floor,
            waits,
            parked: None,
        })
    }

    /// The store with a full tank and a fresh deadline, for one call.
    ///
    /// # Panics
    ///
    /// Never: [`new`](Self::new) already set this store's fuel.
    pub fn armed(&mut self) -> &mut Store<Guest<T>> {
        let budget = self.store.data().budget;
        self.waits.clear();
        self.store
            .set_fuel(budget.fuel)
            .expect("the engine meters fuel");
        self.store.set_epoch_deadline(budget.epoch_deadline_ticks);
        &mut self.store
    }

    /// Run one call to its end on this thread, armed, its waits bounded by the deadline.
    /// After an `Err` the instance is spent: drop it.
    ///
    /// # Errors
    ///
    /// The guest trapped, ran out of its budget, or waited past its deadline.
    pub fn run<'a, R, F>(
        &'a mut self,
        call: impl FnOnce(&'a mut Store<Guest<T>>) -> F,
    ) -> wasmtime::Result<R>
    where
        F: Future<Output = wasmtime::Result<R>> + 'a,
    {
        self.armed();
        self.run_on(call)
    }

    /// [`run`](Self::run) on what is left of the last arming, for a host that gives several
    /// calls one budget.
    ///
    /// # Errors
    ///
    /// As `run`.
    pub fn run_on<'a, R, F>(
        &'a mut self,
        call: impl FnOnce(&'a mut Store<Guest<T>>) -> F,
    ) -> wasmtime::Result<R>
    where
        F: Future<Output = wasmtime::Result<R>> + 'a,
    {
        let limit = self.store.data().budget.deadline();
        let _wake = Wake(self.parked.take());
        crate::wait::block_on_with(limit, self.floor, &self.waits, call(&mut self.store))
    }

    /// [`run`](Self::run) with `limit` in place of the budget's deadline, for a call whose
    /// purpose is to wait.
    ///
    /// # Errors
    ///
    /// As `run`.
    pub fn run_within<'a, R, F>(
        &'a mut self,
        limit: Duration,
        call: impl FnOnce(&'a mut Store<Guest<T>>) -> F,
    ) -> wasmtime::Result<R>
    where
        F: Future<Output = wasmtime::Result<R>> + 'a,
    {
        self.armed();
        let ticks = limit.as_nanos().div_ceil(crate::WATCHDOG_TICK.as_nanos());
        self.store
            .set_epoch_deadline(u64::try_from(ticks).unwrap_or(u64::MAX / 2).max(1));
        let _wake = Wake(self.parked.take());
        crate::wait::block_on_with(limit, self.floor, &self.waits, call(&mut self.store))
    }

    /// Run the store's event loop, armed, as far as it goes without waiting, for a caller
    /// with its own executor. What `call` starts with [`Accessor::spawn`], and the guest's
    /// own unfinished work, goes on at the next poll or the next [`run`](Self::run); `call`
    /// itself does not. `Pending` has registered `cx`.
    ///
    /// # Errors
    ///
    /// The guest trapped or ran out of its budget.
    pub fn poll<R>(
        &mut self,
        cx: &mut Context<'_>,
        call: impl AsyncFnOnce(&Accessor<Guest<T>>) -> R,
    ) -> Poll<wasmtime::Result<R>> {
        self.armed();
        let floor = self.floor;
        let turn = std::pin::pin!(self.store.run_concurrent(call));
        let polled = match floor {
            Floor::Pure => turn.poll(cx),
            Floor::Interactive => {
                wasmtime_wasi::runtime::with_ambient_tokio_runtime(|| turn.poll(cx))
            },
        };
        if polled.is_pending() {
            self.parked = Some(cx.waker().clone());
        }
        polled
    }

    /// This store's [`Waits`], for an import that waits on the host's own work. Only
    /// [`run`](Self::run) and its variants leave the time out of the deadline.
    #[must_use]
    pub fn waits(&self) -> Waits {
        self.waits.clone()
    }

    /// Set a pure guest's clock: the circuit or frame tick its next call sees.
    pub fn set_tick(&mut self, at: Duration) {
        self.store.data().clock.set(at);
    }

    /// Restart a pure guest's randomness from `seed`: the activation's identity, such as a
    /// run, step and attempt, so a replay draws the same values.
    pub fn set_seed(&mut self, seed: u64) {
        let floor = self.floor;
        let guest = self.store.data_mut();
        guest.wasi = context(floor, &guest.clock, seed);
    }

    #[must_use]
    pub fn data(&self) -> &T {
        &self.store.data().data
    }

    pub fn data_mut(&mut self) -> &mut T {
        &mut self.store.data_mut().data
    }

    #[must_use]
    pub fn into_data(self) -> T {
        self.store.into_data().data
    }

    #[must_use]
    pub fn engine(&self) -> &Engine {
        self.store.engine()
    }

    /// The guest's `log` output, oldest first, up to the budget's lines.
    #[must_use]
    pub fn logs(&self) -> &[String] {
        &self.store.data().logs
    }

    /// The most memory the instance asked to hold, in bytes.
    #[must_use]
    pub fn peak_memory(&self) -> usize {
        self.store.data().limiter.peak_memory
    }

    /// Fuel burned since the store was last armed.
    #[must_use]
    pub fn fuel_used(&self) -> u64 {
        let left = self.store.get_fuel().unwrap_or(0);
        self.store.data().budget.fuel.saturating_sub(left)
    }
}
