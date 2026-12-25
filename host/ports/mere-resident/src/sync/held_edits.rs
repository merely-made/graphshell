//! Judges the edits a log keeps aside again, when this machine learns of newer
//! documents and now and then for its clock (machine joining D16).
use catchment::replica::Refusal;
use std::{future::Future, time::Duration};
use tokio::{sync::watch, task::JoinHandle, time::timeout};

const CLOCK: Duration = Duration::from_secs(60 * 60);

/// Runs beside one open log, and must stop before the log's store is opened again.
pub(crate) struct HeldEdits(JoinHandle<()>);

impl HeldEdits {
    /// Take `lists` before the log judges its held edits at opening, so that nothing
    /// learnt in between is missed. `judge` answers false once its owner has gone.
    pub fn follow<F>(mut lists: watch::Receiver<()>, judge: impl Fn() -> F + Send + 'static) -> Self
    where
        F: Future<Output = bool> + Send,
    {
        Self(tokio::spawn(async move {
            while !matches!(timeout(CLOCK, lists.changed()).await, Ok(Err(_))) {
                if !judge().await {
                    return;
                }
            }
        }))
    }

    pub async fn stop(mut self) {
        self.0.abort();
        let _ = (&mut self.0).await;
    }
}

impl Drop for HeldEdits {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// This machine's own edit is taken or refused at once, never held.
pub(crate) fn at_once(refusal: Refusal) -> String {
    match refusal {
        Refusal::Unlisted(why) | Refusal::NotBegun(why) | Refusal::Never(why) => why,
    }
}
