use std::future::Future;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use wasmtime::component::{Accessor, HasSelf, Linker, ResourceTable};
use wasmtime::{Engine, Store, UpdateDeadline};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use crate::budget::Limiter;
use crate::floor::{SEED, TickClock, context};
use crate::{Budget, Floor, Waits, caps, log};

pub struct Guest<T> {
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

    pub fn parts(&mut self) -> (&mut T, WasiCtxView<'_>) {
        let wasi = WasiCtxView {
            ctx: &mut self.wasi,
            table: &mut self.table,
        };
        (&mut self.data, wasi)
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

pub fn link_log<T: Send + 'static>(linker: &mut Linker<Guest<T>>) -> wasmtime::Result<()> {
    log::add_to_linker::<_, HasSelf<Guest<T>>>(linker, |g| g)
}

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

pub struct GuestStore<T: 'static> {
    store: Store<Guest<T>>,
    floor: Floor,
    waits: Waits,
    parked: Option<Waker>,
}

impl<T: Send + 'static> GuestStore<T> {
    pub fn new(
        engine: &Engine,
        floor: Floor,
        budget: Budget,
        granted: Vec<String>,
        data: T,
    ) -> wasmtime::Result<Self> {
        let clock = TickClock::default();
        let mut table = ResourceTable::new();
        table.set_max_capacity(budget.handles);
        let guest = Guest {
            data,
            logs: Vec::new(),
            granted,
            wasi: context(floor, &clock, SEED),
            table,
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

    pub fn armed(&mut self) -> &mut Store<Guest<T>> {
        let budget = self.store.data().budget;
        self.waits.clear();
        self.store
            .set_fuel(budget.fuel)
            .expect("the engine meters fuel");
        self.store.set_epoch_deadline(budget.epoch_deadline_ticks);
        &mut self.store
    }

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

    #[must_use]
    pub fn waits(&self) -> Waits {
        self.waits.clone()
    }

    pub fn set_tick(&mut self, at: Duration) {
        self.store.data().clock.set(at);
    }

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

    #[must_use]
    pub fn logs(&self) -> &[String] {
        &self.store.data().logs
    }

    #[must_use]
    pub fn peak_memory(&self) -> usize {
        self.store.data().limiter.peak_memory
    }

    #[must_use]
    pub fn fuel_used(&self) -> u64 {
        let left = self.store.get_fuel().unwrap_or(0);
        self.store.data().budget.fuel.saturating_sub(left)
    }
}
