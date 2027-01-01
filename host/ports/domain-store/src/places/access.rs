//! A worker owns the connection for the lifetime of the viewer. Dropping
//! the last panel copy closes its read grant. Each refresh checks the owner.
use super::*;
#[derive(Clone)]
pub(super) struct Lease(
    Arc<Mutex<mpsc::Receiver<Result<Option<Reading>, String>>>>,
    pub(super) mpsc::SyncSender<Reference>,
);

impl Panel {
    pub(super) fn request_access(&mut self, here: Location) {
        let Some(c) = self.config.clone() else { return };
        let wake = self.wake.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        let (open, requested) = mpsc::sync_channel(1);
        self.reader = Some(Lease(Arc::new(Mutex::new(rx)), open));
        self.model.other_domains = false;
        self.model.busy = true;
        self.model.notice = "Choose an item in the Mere window.".into();
        let start = std::thread::Builder::new()
            .name("temporary-reading".into())
            .spawn(move || {
                let alert = || {
                    if let Some(wake) = wake.as_ref() {
                        wake()
                    }
                };
                let run = || {
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .map_err(|e| e.to_string())?;
                    rt.block_on(async {
                        let mut client =
                            Client::connect(&c.endpoint, AppId::new(&c.app), c.declaration).await?;
                        client.locations().await?.confirm(here)?;
                        client.request_read(here.home).await?;
                        loop {
                            let value = tokio::time::timeout(
                                Duration::from_secs(8),
                                client.temporary_read(),
                            )
                            .await
                            .map_err(|_| "Owner timed out")??;
                            if let Ok(id) = requested.try_recv() {
                                client.inspect(here.home, id, true).await?;
                            }
                            if tx.send(Ok(value)).is_err() {
                                return Ok::<_, String>(());
                            }
                            alert();
                            tokio::time::sleep(Duration::from_millis(900)).await;
                        }
                    })
                };
                if let Err(why) = run() {
                    let _ = tx.send(Err(why));
                    alert();
                }
            });
        if let Err(why) = start {
            self.end_read(why.to_string())
        }
    }

    pub(super) fn end_read(&mut self, why: String) {
        self.reader = None;
        self.model.temporary = false;
        self.model.busy = false;
        self.model.notice = why;
        self.selected = None;
        self.model.rows.clear();
        self.model.coverage.clear();
        self.model.current = None;
        self.model.other_domains = true;
        if let Some(s) = &mut self.state {
            s.reading = None
        }
    }

    pub(super) fn poll_access(&mut self) -> bool {
        let Some(lease) = &self.reader else {
            return false;
        };
        let result = lease.0.lock().unwrap_or_else(|e| e.into_inner()).try_recv();
        match result {
            Ok(Ok(Some(reading))) => {
                let Some(s) = &mut self.state else {
                    return false;
                };
                if s.browsing.is_none_or(|l| l.home != reading.home) {
                    self.end_read("Mere changed.".into());
                    return true;
                }
                if self.model.temporary && s.reading.as_ref() == Some(&reading) {
                    return false;
                }
                s.reading = Some(reading);
                self.linking = None;
                self.model.temporary = true;
                self.model.busy = false;
                self.model.notice =
                    "Read-only for this session. Closing this view ends access.".into();
                self.render();
                self.model.can_edit = false;
                for row in &mut self.model.rows {
                    row.withdraw = None
                }
            },
            Ok(Ok(None)) | Err(mpsc::TryRecvError::Empty) => return false,
            Ok(Err(why)) => self.end_read(why),
            Err(_) => self.end_read("The reader disconnected.".into()),
        }
        true
    }
}
