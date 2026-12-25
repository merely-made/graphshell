use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::Thread;
use std::time::{Duration, Instant};

use crate::Floor;

struct Unpark(Thread);

impl Wake for Unpark {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

#[derive(Clone, Default)]
pub struct Waits(Arc<Ledger>);

#[derive(Default)]
struct Ledger {
    open: AtomicUsize,
    owed: AtomicU64,
}

struct Open<'a>(&'a Ledger);

impl Drop for Open<'_> {
    fn drop(&mut self) {
        self.0.open.fetch_sub(1, Ordering::AcqRel);
    }
}

impl Waits {
    pub async fn wait<F: Future>(&self, limit: Duration, work: F) -> Option<F::Output> {
        self.0.open.fetch_add(1, Ordering::AcqRel);
        let _open = Open(&self.0);
        tokio::time::timeout(limit, work).await.ok()
    }

    pub(crate) fn clear(&self) {
        self.0.owed.store(0, Ordering::Release);
    }

    pub(crate) fn take_ticks(&self) -> u64 {
        let tick = u64::try_from(crate::WATCHDOG_TICK.as_nanos()).unwrap_or(u64::MAX);
        self.0.owed.swap(0, Ordering::AcqRel).div_ceil(tick)
    }
}

pub fn block_on<R>(
    limit: Duration,
    floor: Floor,
    call: impl Future<Output = wasmtime::Result<R>>,
) -> wasmtime::Result<R> {
    block_on_with(limit, floor, &Waits::default(), call)
}

pub(crate) fn block_on_with<R>(
    limit: Duration,
    floor: Floor,
    waits: &Waits,
    call: impl Future<Output = wasmtime::Result<R>>,
) -> wasmtime::Result<R> {
    match floor {
        Floor::Pure => drive(limit, waits, call),
        Floor::Interactive => {
            wasmtime_wasi::runtime::with_ambient_tokio_runtime(|| drive(limit, waits, call))
        },
    }
}

fn drive<R>(
    limit: Duration,
    waits: &Waits,
    call: impl Future<Output = wasmtime::Result<R>>,
) -> wasmtime::Result<R> {
    let waker = Waker::from(Arc::new(Unpark(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    let started = Instant::now();
    let mut left_out = Duration::ZERO;
    let mut call = pin!(call);
    loop {
        if let Poll::Ready(result) = call.as_mut().poll(&mut cx) {
            return result;
        }
        let parked = Instant::now();
        if waits.0.open.load(Ordering::Acquire) > 0 {
            std::thread::park();
            let stood = parked.elapsed();
            left_out += stood;
            let nanos = u64::try_from(stood.as_nanos()).unwrap_or(u64::MAX);
            waits.0.owed.fetch_add(nanos, Ordering::AcqRel);
            continue;
        }
        let left = (limit + left_out).saturating_sub(parked - started);
        if left.is_zero() {
            return Err(wasmtime::Error::msg(format!(
                "the guest was still waiting at its deadline ({limit:?})"
            )));
        }
        std::thread::park_timeout(left);
    }
}

pub async fn pause(time: Duration) {
    tokio::time::sleep(time).await;
}
