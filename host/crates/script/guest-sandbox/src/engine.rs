use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use wasmtime::component::Component;
use wasmtime::{Config, Engine};

#[cfg(all(feature = "pulley", target_pointer_width = "64"))]
const PULLEY_TARGET: &str = "pulley64";
#[cfg(all(feature = "pulley", target_pointer_width = "32"))]
const PULLEY_TARGET: &str = "pulley32";

pub const MAX_COMPONENT_BYTES: usize = 16 * 1024 * 1024;

pub const WATCHDOG_TICK: Duration = Duration::from_millis(5);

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

pub fn guarded_engine() -> wasmtime::Result<Engine> {
    let mut config = engine_config();
    config.consume_fuel(true).epoch_interruption(true);
    Engine::new(&config)
}

pub fn compile(engine: &Engine, bytes: &[u8]) -> wasmtime::Result<Component> {
    if bytes.len() > MAX_COMPONENT_BYTES {
        wasmtime::bail!("component exceeds {MAX_COMPONENT_BYTES} bytes");
    }
    Component::from_binary(engine, bytes)
}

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

#[must_use]
pub fn watchdog(engine: &Engine) -> Watchdog {
    Watchdog::start(engine.clone(), WATCHDOG_TICK)
}
