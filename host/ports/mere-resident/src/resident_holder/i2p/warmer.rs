use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use tokio::sync::watch;
use transport::i2p::{I2pSession, Key};

use super::{FIRST_SESSION_RETRY, HEALTHY_SESSION_RUN, I2pRouter, MAX_SESSION_RETRY};

type Slot = Arc<Mutex<Option<(u64, I2pSession)>>>;

/// Keeps one unpublished client session open in the background. Sessions count from 1.
pub(crate) struct TransientWarmer {
    slot: Slot,
    stale: watch::Sender<u64>,
    ready: watch::Receiver<u64>,
}

impl TransientWarmer {
    pub fn current(&self) -> Option<(u64, I2pSession)> {
        let slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        slot.clone().filter(|(_, session)| session.is_alive())
    }

    pub fn epoch(&self) -> Option<u64> {
        self.current().map(|(epoch, _)| epoch)
    }

    /// Asks for a session newer than `stale`. The present one serves until that is ready.
    pub fn renew(&self, stale: u64) {
        self.stale.send_if_modified(|known| {
            let newer = stale > *known;
            *known = stale.max(*known);
            newer
        });
    }

    pub fn watch_ready(&self) -> watch::Receiver<u64> {
        self.ready.clone()
    }
}

impl I2pRouter {
    pub(crate) fn spawn_transient_warmer(&self, stopped: watch::Receiver<bool>) -> TransientWarmer {
        let slot = Slot::default();
        let (ready_tx, ready) = watch::channel(0);
        let (stale, stale_rx) = watch::channel(0);
        let router = self.clone();
        let warmed = slot.clone();
        tokio::spawn(async move {
            keep_warm(&router, &warmed, &ready_tx, stale_rx, stopped).await;
            put(&warmed, None);
        });
        TransientWarmer { slot, stale, ready }
    }
}

fn put(slot: &Slot, session: Option<(u64, I2pSession)>) {
    *slot.lock().unwrap_or_else(PoisonError::into_inner) = session;
}

async fn keep_warm(
    router: &I2pRouter,
    slot: &Slot,
    ready: &watch::Sender<u64>,
    mut stale: watch::Receiver<u64>,
    mut stopped: watch::Receiver<bool>,
) {
    let mut wait = FIRST_SESSION_RETRY;
    let mut epoch = 0u64;
    loop {
        let made = router.acquire_session(Key::Transient, false, &mut stopped);
        let Some(session) = made.await else {
            return;
        };
        let opened_at = Instant::now();
        epoch += 1;
        put(slot, Some((epoch, session.clone())));
        ready.send_replace(epoch);
        let wanted = async { stale.wait_for(|stale| *stale >= epoch).await.is_ok() };
        tokio::select! {
            _ = stopped.wait_for(|stop| *stop) => return,
            () = session.closed() => {},
            wanted = wanted => match wanted {
                true => continue,
                false => return,
            },
        }
        put(slot, None);
        router.note_session_closed();
        if opened_at.elapsed() >= HEALTHY_SESSION_RUN {
            wait = FIRST_SESSION_RETRY;
        }
        tokio::select! {
            _ = stopped.wait_for(|stop| *stop) => return,
            () = tokio::time::sleep(wait) => {},
        }
        wait = (wait * 2).min(MAX_SESSION_RETRY);
    }
}
