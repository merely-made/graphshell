use std::task::Waker;
use std::time::Duration;

#[cfg(target_family = "wasm")]
pub(super) fn wake_after(delay: Duration, waker: Waker) {
    std::thread::sleep(delay);
    waker.wake();
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn wake_after(delay: Duration, waker: Waker) {
    use std::sync::{OnceLock, mpsc};
    use std::time::Instant;

    type Due = (Instant, Waker);
    static TIMER: OnceLock<mpsc::Sender<Due>> = OnceLock::new();

    fn keep(asked: mpsc::Receiver<Due>) {
        let mut waits: Vec<Due> = Vec::new();
        loop {
            let next = match waits.iter().map(|(at, _)| *at).min() {
                Some(at) => asked
                    .recv_timeout(at.saturating_duration_since(Instant::now()))
                    .ok(),
                None => match asked.recv() {
                    Ok(due) => Some(due),
                    Err(_) => return,
                },
            };
            waits.extend(next);
            let now = Instant::now();
            for (_, waker) in waits.extract_if(.., |(at, _)| *at <= now) {
                waker.wake();
            }
        }
    }

    let timer = TIMER.get_or_init(|| {
        let (ask, asked) = mpsc::channel();
        std::thread::spawn(move || keep(asked));
        ask
    });
    let _ = timer.send((Instant::now() + delay, waker));
}
