use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Session {
    pub id: SessionId,
    pub heads: usize,
    pub trashed: bool,
    pub fork: bool,
}

impl<D: DomainDoor> DomainClient<D> {
    pub async fn listed(&mut self) -> Result<Vec<Session>, String> {
        self.refresh().await?;
        let mut sessions = BTreeMap::<SessionId, Session>::new();
        for entry in self.entries().await? {
            let id = entry.id();
            let session = sessions.entry(id).or_insert(Session {
                id,
                heads: 0,
                trashed: true,
                fork: entry.fork,
            });
            session.heads += 1;
            session.trashed &= entry.trashed;
        }
        Ok(sessions.into_values().collect())
    }

    pub async fn line(&mut self, id: SessionId) -> Result<Option<Line>, String> {
        Ok(self.steady_lines(Some(id)).await?.pop())
    }

    pub async fn begin<T>(
        &mut self,
        title: &str,
        change: impl FnOnce(&mut Graph) -> Result<T, String>,
    ) -> Result<(SessionId, T), String> {
        let made = self.empty(title).await?;
        let value = self.apply(Over::Version, change).await?;
        Ok((made, value))
    }

    pub async fn start(
        &mut self,
        title: &str,
        edits: Vec<CapturedDelta>,
    ) -> Result<(SessionId, Graph), String> {
        let made = self.empty(title).await?;
        let base = self.graph()?;
        if let Err(reason) = self.submit(Over::Version, &base, edits).await {
            let _ = self.trash(made).await;
            return Err(reason);
        }
        Ok((made, self.graph()?))
    }

    pub async fn save(&mut self, line: &Line, edits: Vec<CapturedDelta>) -> Result<Graph, String> {
        let head = line.heads.first().ok_or("that session has no version")?;
        self.stand_on(head).await?;
        let over = Over::line(line);
        if matches!(over, Over::Versions(_)) || !edits.is_empty() {
            self.submit(over, &head.graph, edits).await?;
        }
        self.graph()
    }

    async fn empty(&mut self, title: &str) -> Result<SessionId, String> {
        self.refresh().await?;
        let before = self.session_ids()?;
        self.mint(title).await?;
        // The one just made is attached; another machine's may have arrived beside it.
        let attached = self.envelope.as_ref().map(|stood| stood.session);
        let listed = self.session_ids()?.into_iter().map(|(_, id)| id);
        let made = attached
            .into_iter()
            .chain(listed)
            .find(|id| before.iter().all(|(_, held)| held != id))
            .ok_or("the new session is not listed")?;
        self.attach(made).await?;
        Ok(made)
    }

    pub async fn trash(&mut self, id: SessionId) -> Result<(), String> {
        self.turn(id, wire::TRASH_SESSION_INTENT, false).await
    }

    pub async fn restore(&mut self, id: SessionId) -> Result<(), String> {
        self.turn(id, wire::RESTORE_SESSION_INTENT, true).await
    }

    async fn turn(&mut self, id: SessionId, intent: &str, trashed: bool) -> Result<(), String> {
        self.refresh().await?;
        let (mut found, mut missed) = (false, 0);
        loop {
            let mut entries = self.entries().await?.into_iter();
            let mut ours = entries.by_ref().filter(|entry| entry.id() == id).peekable();
            found |= ours.peek().is_some();
            let Some(entry) = ours.find(|entry| entry.trashed == trashed) else {
                break;
            };
            missed = if self.act(&entry, intent).await? { 0 } else { missed + 1 };
            if missed == TRIES {
                return Err(MOVED.into());
            }
        }
        if found {
            Ok(())
        } else {
            Err("that session is no longer available".into())
        }
    }
}
