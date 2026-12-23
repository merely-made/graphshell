use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

use crate::err;

pub type Reply<T> = Sender<Result<T, String>>;

pub struct Worker<T> {
    asks: Option<Mutex<Sender<T>>>,
    thread: Option<JoinHandle<()>>,
}

impl<T: Send + 'static> Worker<T> {
    pub fn start(
        name: String,
        body: impl FnOnce(&tokio::runtime::Runtime, Reply<()>, Receiver<T>) + Send + 'static,
    ) -> Result<Self, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(err)?;
        let (asks, received) = channel();
        let (opened, ready) = channel();
        let thread = std::thread::Builder::new()
            .name(name)
            .spawn(move || body(&runtime, opened, received))
            .map_err(err)?;
        ready.recv().map_err(|_| closed())??;
        Ok(Self {
            asks: Some(Mutex::new(asks)),
            thread: Some(thread),
        })
    }

    pub fn ask<R>(&self, ask: impl FnOnce(Reply<R>) -> T) -> Result<R, String> {
        let (reply, answer) = channel();
        let asks = self.asks.as_ref().ok_or_else(closed)?;
        let sent = asks
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .send(ask(reply));
        sent.map_err(|_| closed())?;
        answer.recv().map_err(|_| closed())?
    }
}

impl<T> Drop for Worker<T> {
    fn drop(&mut self) {
        self.asks = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub fn closed() -> String {
    "the shared store is closed".into()
}
