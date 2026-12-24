use kernel::graph::{CapturedDelta, Graph};
use mere_resident::domain_client::{ATTEMPTS, MOVED, Seen, Session, Versions};
use pandect::SessionId;

use crate::Attached;

pub type Edits = Box<dyn Fn(&Versions<Graph>) -> Result<Vec<CapturedDelta>, String> + Send>;

pub trait SessionDomain: Send + Sync {
    fn reached(&self) -> Result<Seen, String>;
    fn sessions(&self) -> Result<Vec<Session>, String>;
    fn session(&self, id: SessionId) -> Result<Option<Versions<Graph>>, String>;
    fn begin(&self, edits: Vec<CapturedDelta>) -> Result<(SessionId, Graph), String>;
    fn save(&self, id: SessionId, edits: Edits) -> Result<Graph, String>;
    fn trash(&self, id: SessionId) -> Result<(), String>;
    fn restore(&self, id: SessionId) -> Result<(), String>;
}

fn copied(graph: &Graph) -> Result<Graph, String> {
    Ok(graph.clone())
}

impl SessionDomain for Attached {
    fn reached(&self) -> Result<Seen, String> {
        self.work(|client| Box::pin(client.reached()))
    }

    fn sessions(&self) -> Result<Vec<Session>, String> {
        self.work(|client| Box::pin(client.listed()))
    }

    fn session(&self, id: SessionId) -> Result<Option<Versions<Graph>>, String> {
        self.work(move |client| {
            Box::pin(async move {
                let line = client.line(id).await?;
                line.map(|line| line.versions(copied)).transpose()
            })
        })
    }

    fn begin(&self, edits: Vec<CapturedDelta>) -> Result<(SessionId, Graph), String> {
        self.work(|client| Box::pin(client.start("", edits)))
    }

    fn save(&self, id: SessionId, edits: Edits) -> Result<Graph, String> {
        self.work(move |client| {
            Box::pin(async move {
                for _ in 0..ATTEMPTS {
                    let line = client.line(id).await?.ok_or("that session is not open")?;
                    let steps = edits(&line.versions(copied)?)?;
                    match client.save(&line, steps).await {
                        Err(reason) if reason == MOVED => {},
                        saved => return saved,
                    }
                }
                Err(MOVED.into())
            })
        })
    }

    fn trash(&self, id: SessionId) -> Result<(), String> {
        self.work(move |client| Box::pin(client.trash(id)))
    }

    fn restore(&self, id: SessionId) -> Result<(), String> {
        self.work(move |client| Box::pin(client.restore(id)))
    }
}
