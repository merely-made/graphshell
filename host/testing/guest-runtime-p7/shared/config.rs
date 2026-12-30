use wasmtime::Config;

pub fn embedded(config: &mut Config) {
    config.signals_based_traps(false);
    config.memory_init_cow(false);
    config.memory_reservation(0);
    config.memory_guard_size(0);
    config.memory_reservation_for_growth(0);
}

pub fn guarded(config: &mut Config) {
    config.consume_fuel(true);
    config.epoch_interruption(true);
}

// All P7 imports are deterministic. Run Wasmtime's scheduler including
// self-wakes, but never park the page thread waiting for external I/O.
pub fn drive<T>(future: impl Future<Output = wasmtime::Result<T>>) -> wasmtime::Result<T> {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::task::{Context, Poll, Wake, Waker};

    struct Ready(AtomicBool);
    impl Wake for Ready {
        fn wake(self: Arc<Self>) {
            self.0.store(true, Ordering::Release);
        }
    }

    let ready = Arc::new(Ready(AtomicBool::new(false)));
    let waker = Waker::from(ready.clone());
    let mut cx = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        if let Poll::Ready(result) = future.as_mut().poll(&mut cx) {
            return result;
        }
        if !ready.0.swap(false, Ordering::Acquire) {
            wasmtime::bail!("P7 fixture suspended without a wake");
        }
    }
}
