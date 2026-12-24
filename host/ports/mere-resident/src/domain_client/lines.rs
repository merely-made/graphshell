use super::*;

mod sessions;
pub use sessions::Session;

pub struct Head {
    pub session: SessionId,
    pub graph: Graph,
    head: Option<String>,
    revision: scenotime::Revision,
}

struct Entry {
    instance: sceno::InstanceId,
    session: SessionId,
    line: Option<SessionId>,
    head: Option<String>,
    fork: bool,
    trashed: bool,
    shared: Vec<ContentHash>,
}

impl Entry {
    fn id(&self) -> SessionId {
        self.line.unwrap_or(self.session)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen(scenotime::SceneEpoch, scenotime::Revision);

pub struct Line {
    pub id: SessionId,
    pub heads: Vec<Head>,
    pub shared: Vec<Graph>,
    pub retired: bool,
    pub causal: bool,
}

pub struct Versions<R> {
    pub heads: Vec<R>,
    pub shared: Vec<R>,
    pub retired: bool,
}

impl Line {
    pub fn versions<R, E>(&self, read: impl Fn(&Graph) -> Result<R, E>) -> Result<Versions<R>, E> {
        Ok(Versions {
            heads: self
                .heads
                .iter()
                .map(|head| read(&head.graph))
                .collect::<Result<_, _>>()?,
            shared: self.shared.iter().map(&read).collect::<Result<_, _>>()?,
            retired: self.retired,
        })
    }
}

pub fn combine<R: Clone, E>(
    lines: &[Versions<R>],
    merge: impl Fn(&[R], &R, &R) -> Result<R, E>,
) -> Result<Option<R>, E> {
    let mut held: Option<R> = None;
    for line in lines {
        let Some((first, rest)) = line.heads.split_first() else {
            continue;
        };
        let folded = rest.iter().try_fold(first.clone(), |earlier, next| {
            merge(&line.shared, &earlier, next)
        })?;
        let known: &[R] = if line.retired { &line.shared } else { &[] };
        held = Some(match held {
            Some(earlier) => merge(known, &earlier, &folded)?,
            None => folded,
        });
    }
    Ok(held)
}

impl<D: DomainDoor> DomainClient<D> {
    pub async fn lines(&mut self) -> Result<Vec<Line>, String> {
        self.steady_lines(None).await
    }

    async fn steady_lines(&mut self, only: Option<SessionId>) -> Result<Vec<Line>, String> {
        for _ in 0..ATTEMPTS {
            self.refresh().await?;
            let before = self.revision();
            let lines = self.read_lines(only).await?;
            if self.revision() == before {
                return Ok(lines);
            }
        }
        Err(MOVED.into())
    }

    pub fn seen(&self) -> Option<Seen> {
        let scene = &self.projection.as_ref()?.scene;
        Some(Seen(scene.epoch, scene.revision))
    }

    pub async fn moved(&mut self, since: Option<Seen>) -> Result<bool, String> {
        Ok(since != Some(self.reached().await?))
    }

    pub async fn reached(&mut self) -> Result<Seen, String> {
        let now = self.named(wire::MERE_GRAPH).await?.scene;
        Ok(Seen(now.epoch, now.revision))
    }

    pub async fn discard(&mut self, lines: &[Line]) -> Result<(), String> {
        let mut heads = lines.iter().flat_map(|line| &line.heads).peekable();
        if let Some(first) = heads.peek() {
            self.stand_on(first).await?;
        }
        for head in heads {
            self.retire(head).await?;
        }
        Ok(())
    }

    async fn read_lines(&mut self, only: Option<SessionId>) -> Result<Vec<Line>, String> {
        let attached = self.envelope.as_ref().map(|envelope| envelope.session);
        let mut lines = BTreeMap::<SessionId, Line>::new();
        let mut causal = false;
        let mut live = Vec::new();
        for entry in self.entries().await? {
            causal |= entry.line.is_some();
            let id = entry.id();
            if only.map_or(entry.fork, |only| only != id) {
                continue;
            }
            let fresh = !lines.contains_key(&id);
            let line = lines.entry(id).or_insert_with(|| Line {
                id,
                heads: Vec::new(),
                shared: Vec::new(),
                retired: false,
                causal: false,
            });
            if fresh {
                for base in &entry.shared {
                    line.shared.push(self.shared_graph(*base).await?);
                }
            }
            if entry.trashed {
                line.retired = true;
            } else {
                live.push((id, entry));
            }
        }
        for (line, entry) in live {
            self.attach(entry.session).await?;
            let envelope = self.envelope.clone().ok_or("no session is attached")?;
            if envelope.read_only {
                continue;
            }
            let line = lines.get_mut(&line).ok_or("that session has no line")?;
            line.heads.push(Head {
                session: entry.session,
                head: entry.head,
                revision: envelope.revision,
                graph: envelope.into_graph()?,
            });
        }
        if let Some(id) = attached {
            self.attach(id).await?;
        }
        let mut lines: Vec<_> = lines.into_values().collect();
        lines.retain(|line| !line.heads.is_empty());
        lines.sort_by_key(|line| (line.retired, line.id));
        for line in &mut lines {
            line.causal = causal;
        }
        Ok(lines)
    }

    async fn entries(&mut self) -> Result<Vec<Entry>, String> {
        let sessions = self.sessions.clone().ok_or("refresh the domain first")?;
        let mut entries = Vec::new();
        for (instance, session) in self.session_ids()? {
            let card = self.card(&sessions, instance).await?;
            let badge = |wanted| card.badges.iter().any(|badge| badge == wanted);
            let value = |label| {
                let found = card.values.iter().find(|value| value.label == label);
                found.map(|value| value.value.clone())
            };
            let line = value(wire::LINE_LABEL).map(|id| uuid::Uuid::parse_str(&id));
            entries.push(Entry {
                instance,
                session,
                line: line.transpose().map_err(err)?.map(SessionId::from_uuid),
                head: value(wire::HEAD_LABEL),
                fork: badge(wire::FORK_BADGE),
                trashed: badge(wire::TRASHED_BADGE),
                shared: card.media,
            });
        }
        Ok(entries)
    }

    async fn shared_graph(&mut self, base: ContentHash) -> Result<Graph, String> {
        let sessions = self.sessions.clone().ok_or("refresh the domain first")?;
        let bytes = self.resource(&sessions, base).await?;
        let base: wire::SessionGraphV1 = serde_json::from_slice(&bytes).map_err(err)?;
        base.into_graph()
    }

    pub async fn settle<T>(
        &mut self,
        title: &str,
        lines: &[Line],
        change: impl FnOnce(&mut Graph) -> Result<T, String>,
    ) -> Result<T, String> {
        let Some((kept, others)) = lines.split_first() else {
            return Ok(self.begin(title, change).await?.1);
        };
        self.stand_on(&kept.heads[0]).await?;
        let intent = match kept.heads.len() {
            1 => wire::APPLY_EDITS_INTENT,
            _ => wire::RESOLVE_HEADS_INTENT,
        };
        let value = self.apply(intent, change).await?;
        for head in others.iter().flat_map(|line| &line.heads) {
            self.retire(head).await?;
        }
        if !others.is_empty() {
            self.attach(kept.id).await?;
        }
        Ok(value)
    }

    pub async fn edit_head<T>(
        &mut self,
        head: &Head,
        change: impl FnOnce(&mut Graph) -> Result<T, String>,
    ) -> Result<T, String> {
        self.stand_on(head).await?;
        self.apply(wire::APPLY_EDITS_INTENT, change).await
    }

    async fn stand_on(&mut self, head: &Head) -> Result<(), String> {
        self.refresh().await?;
        self.attach(head.session).await.map_err(|_| MOVED)?;
        let current = self.envelope.as_ref().map(|envelope| envelope.revision);
        if current != Some(head.revision) {
            return Err(MOVED.into());
        }
        Ok(())
    }

    async fn retire(&mut self, head: &Head) -> Result<(), String> {
        let mut entries = self.entries().await?.into_iter();
        let same = |entry: &Entry| match head.head {
            Some(_) => entry.head == head.head,
            None => entry.head.is_none() && entry.session == head.session,
        };
        let Some(entry) = entries.find(|entry| same(entry) && !entry.trashed) else {
            return Ok(());
        };
        self.act(&entry, wire::TRASH_SESSION_INTENT).await
    }

    pub(super) async fn send_beside(&mut self, part: Vec<CapturedDelta>) -> Result<(), String> {
        let before: Vec<_> = self.entries().await?.into_iter().map(|e| e.head).collect();
        self.send(wire::APPLY_EDITS_INTENT, part).await?;
        let mut new = self.entries().await?.into_iter();
        let mut new = new.by_ref().filter(|entry| !before.contains(&entry.head));
        match (new.next(), new.next()) {
            (Some(ours), None) => self.attach(ours.session).await,
            _ => Err(MOVED.into()),
        }
    }

    async fn act(&mut self, entry: &Entry, intent: &str) -> Result<(), String> {
        let action = wire::SessionsActionV1::on(entry.session);
        let payload = chirograph::wire::encode(&action).map_err(err)?;
        let sessions = self.sessions.as_ref().ok_or("refresh the domain first")?;
        let mut intent = invocation(sessions, intent, payload);
        intent.target = entry.instance;
        accepted(self.door.invoke(intent).await?)?;
        self.refresh().await
    }
}
