use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::{OtherDevices, err};

pub struct Watch {
    arrived: Arc<AtomicBool>,
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Watch {
    pub fn start(
        others: Arc<dyn OtherDevices>,
        wake: Arc<dyn Fn() + Send + Sync>,
        every: Duration,
    ) -> Result<Self, String> {
        let arrived = Arc::new(AtomicBool::new(false));
        let (stop, stopped) = channel::<()>();
        let seen = arrived.clone();
        let thread = std::thread::Builder::new()
            .name("other-devices".into())
            .spawn(move || {
                while stopped.recv_timeout(every) == Err(RecvTimeoutError::Timeout) {
                    if seen.load(Ordering::Acquire) || others.waiting().unwrap_or(false) {
                        seen.store(true, Ordering::Release);
                        wake();
                    }
                }
            })
            .map_err(err)?;
        Ok(Self {
            arrived,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    pub fn arrived(&self) -> bool {
        self.arrived.load(Ordering::Acquire)
    }

    pub fn taken(&self) {
        self.arrived.store(false, Ordering::Release);
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.stop = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
