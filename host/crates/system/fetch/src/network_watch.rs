use std::{io, pin::pin, thread};

use futures_util::future;
use n0_watcher::Watcher as _;
use netwatch::netmon::Monitor;
use tokio::sync::oneshot;

pub struct NetworkWatch {
    _open: oneshot::Sender<()>,
}

impl NetworkWatch {
    pub fn start(changed: impl Fn() + Send + 'static) -> io::Result<Self> {
        let (open, closed) = oneshot::channel();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        thread::Builder::new()
            .name("network-watch".into())
            .spawn(move || {
                runtime.block_on(future::select(closed, pin!(follow(changed))));
            })?;
        Ok(Self { _open: open })
    }
}

async fn follow(changed: impl Fn()) {
    let monitor = match Monitor::new().await {
        Ok(monitor) => monitor,
        Err(error) => return tracing::warn!(%error, "network changes go unnoticed"),
    };
    let mut states = monitor.interface_state();
    let mut before = states.get();
    while let Ok(now) = states.updated().await {
        if now.is_major_change(&before) {
            changed();
        }
        before = now;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn dropping_the_watch_ends_its_thread() {
        let held = Arc::new(());
        let seen = held.clone();
        let watch = NetworkWatch::start(move || {
            let _ = &seen;
        })
        .unwrap();
        assert_eq!(Arc::strong_count(&held), 2);
        drop(watch);
        let deadline = Instant::now() + Duration::from_secs(10);
        while Arc::strong_count(&held) > 1 {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(10));
        }
    }
}
