//! Resident-local mailboxes. Only Desk can originate a task. An admitted
//! connection can claim work for its own app, never create a write ticket.
use super::super::{ReservoirEndpoint, copies::native::Access};
use super::*;
use std::{collections::HashMap, time::Instant};
use tokio::sync::oneshot;

#[derive(Default)]
pub(in crate::resident_reservoir) struct Broker(Mutex<HashMap<Uuid, Slot>>);

struct Slot {
    app: String,
    seen: Instant,
    pending: Option<Pending>,
}
struct Pending {
    id: Uuid,
    access: Access,
    task: Option<Task>,
    reply: oneshot::Sender<Result<Answer, String>>,
}
impl Slot {
    fn available(&self) -> bool {
        self.seen.elapsed() < Duration::from_secs(8)
            && self.pending.as_ref().is_none_or(|p| p.reply.is_closed())
    }
}

impl Broker {
    pub(in crate::resident_reservoir) fn provider(&self, app: &str) -> Option<Uuid> {
        self.0
            .lock()
            .ok()?
            .iter()
            .filter(|(_, s)| s.app == app && s.available())
            .map(|(id, _)| *id)
            .min()
    }

    // Never hold the store lock (or this mutex) while calling into an app:
    // planning and committing may open two owner routes.
    pub(in crate::resident_reservoir) async fn ask(
        &self,
        access: &Access,
        task: Task,
    ) -> Result<Answer, String> {
        let (reply, rx) = oneshot::channel();
        let installing = matches!(task, Task::Install(_) | Task::InstallIn(..));
        {
            let mut all = self.0.lock().map_err(|_| GONE)?;
            let slot = all.get_mut(&access.provider).ok_or(GONE)?;
            if slot.app != access.app || !slot.available() {
                return Err(GONE.into());
            }
            slot.pending = Some(Pending {
                id: Uuid::new_v4(),
                access: access.clone(),
                task: Some(task),
                reply,
            });
        }
        let closed = if installing {
            "Installation not confirmed. Inspect the destination before making another copy."
        } else {
            GONE
        };
        tokio::time::timeout(Duration::from_secs(120), rx)
            .await
            .map_err(|_| closed)?
            .map_err(|_| closed)?
    }

    pub(in crate::resident_reservoir) fn release(&self, connection: Uuid) {
        if let Ok(mut all) = self.0.lock() {
            all.remove(&connection);
        }
    }

    pub(in crate::resident_reservoir) fn handle(
        &self,
        endpoint: &ReservoirEndpoint,
        app: &str,
        request: Request,
    ) -> Result<Reply, String> {
        let connection = endpoint.connection;
        let (id, access) = {
            let mut all = self.0.lock().map_err(|_| GONE)?;
            if !matches!(request, Request::Poll) && !all.contains_key(&connection) {
                return Err(GONE.into());
            }
            let slot = all.entry(connection).or_insert_with(|| Slot {
                app: app.into(),
                seen: Instant::now(),
                pending: None,
            });
            if slot.app != app {
                return Err(GONE.into());
            }
            slot.seen = Instant::now();
            let Some(job) = slot.pending.as_ref().filter(|j| !j.reply.is_closed()) else {
                slot.pending = None;
                return if matches!(request, Request::Poll) {
                    Ok(Reply::Wait)
                } else {
                    Err(GONE.into())
                };
            };
            match request {
                Request::Reply(id, answer) if id == job.id && job.task.is_none() => {
                    let _ = slot.pending.take().ok_or(GONE)?.reply.send(answer);
                    return Ok(Reply::Ok);
                },
                Request::Check(id) if id == job.id && job.task.is_none() => {},
                Request::Poll if job.task.is_some() => {},
                _ => return Err(GONE.into()),
            }
            (job.id, job.access.clone())
        };
        endpoint.run(access.verify(endpoint))?;
        let mut all = self.0.lock().map_err(|_| GONE)?;
        let job = all
            .get_mut(&connection)
            .and_then(|s| s.pending.as_mut())
            .filter(|j| j.id == id && !j.reply.is_closed())
            .ok_or(GONE)?;
        if matches!(request, Request::Check(_)) {
            Ok(Reply::Ok)
        } else {
            Ok(Reply::Work(id, access.pair(), job.task.take().ok_or(GONE)?))
        }
    }
}
