use super::*;

mod sessions;
pub use sessions::Session;

pub struct Head {
    pub session: SessionId,
    pub graph: Graph,
    pub(super) head: Option<String>,
    revision: scenotime::Revision,
}

pub(super) struct Entry {
    instance: sceno::InstanceId,
    pub(super) session: SessionId,
    line: Option<SessionId>,
    pub(super) head: Option<String>,
    fork: bool,
    pub(super) trashed: bool,
    shared: Vec<ContentHash>,
}

impl Entry {
    pub(super) fn id(&self) -> SessionId {
        self.line.unwrap_or(self.session)
    }

    fn version(&self) -> String {
        version(self.head.as_ref(), self.session)
    }
}

/// The sessions wanted, each with what its versions share and whether part of it was trashed.
#[derive(Default)]
struct Listed {
    lines: BTreeMap<SessionId, (Vec<Graph>, bool)>,
    live: Vec<(SessionId, Entry)>,
    causal: bool,
}

impl Listed {
    fn lines(self, read: &BTreeMap<String, Stood>) -> Vec<Line> {
        let mut heads = BTreeMap::<SessionId, Vec<Head>>::new();
        for (id, entry) in self.live {
            let stood = &read[&entry.version()];
            if !stood.read_only {
                heads.entry(id).or_default().push(Head {
                    session: entry.session,
                    head: entry.head,
                    revision: stood.at.1,
                    graph: (*stood.graph).clone(),
                });
            }
        }
        let lines = self.lines.into_iter().filter_map(|(id, (shared, retired))| {
            Some(Line {
                id,
                heads: heads.remove(&id)?,
                shared,
                retired,
                causal: self.causal,
            })
        });
        let mut lines: Vec<_> = lines.collect();
        lines.sort_by_key(|line| (line.retired, line.id));
        lines
    }
}

fn version(head: Option<&String>, session: SessionId) -> String {
    head.cloned().unwrap_or_else(|| session.as_uuid().to_string())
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

    /// A version never changes, so one that was read stays read while other edits arrive.
    async fn steady_lines(&mut self, only: Option<SessionId>) -> Result<Vec<Line>, String> {
        self.refresh().await?;
        let attached = self.envelope.as_ref().map(|stood| stood.session);
        let mut read = BTreeMap::<String, Stood>::new();
        for _ in 0..TRIES {
            let at = self.position();
            let listed = self.list(only).await?;
            for (_, entry) in &listed.live {
                if read.contains_key(&entry.version()) {
                    continue;
                }
                match self.attach(entry.session).await {
                    Err(reason) if reason == MOVED => break,
                    done => done?,
                }
                let stood = self.envelope.clone().ok_or("no session is attached")?;
                read.insert(version(stood.head.as_ref(), stood.session), stood);
            }
            let still = self.position().map(|now| now.1) == at.map(|at| at.1);
            let mut live = listed.live.iter();
            if live.all(|(_, entry)| {
                read.contains_key(&entry.version()) && (still || entry.head.is_some())
            }) {
                match attached {
                    Some(id) => match self.attach(id).await {
                        Err(reason) if reason == MOVED => {},
                        done => done?,
                    },
                    None => {},
                }
                self.read = self.position().zip(at).map(|(now, at)| Seen(now.0, at.1));
                return Ok(listed.lines(&read));
            }
            read.retain(|_, stood| stood.head.is_some());
        }
        Err(MOVED.into())
    }

    fn position(&self) -> Option<Seen> {
        let scene = &self.projection.as_ref()?.scene;
        Some(Seen(scene.epoch, scene.revision))
    }

    /// Where the domain stood when it was last read. What arrived during the reading comes after.
    pub fn seen(&self) -> Option<Seen> {
        self.read.or_else(|| self.position())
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

    async fn list(&mut self, only: Option<SessionId>) -> Result<Listed, String> {
        let mut listed = Listed::default();
        for entry in self.entries().await? {
            listed.causal |= entry.line.is_some();
            let id = entry.id();
            if only.map_or(entry.fork, |only| only != id) {
                continue;
            }
            if !listed.lines.contains_key(&id) {
                let mut shared = Vec::new();
                for base in &entry.shared {
                    shared.push(self.shared_graph(*base).await?);
                }
                listed.lines.insert(id, (shared, false));
            }
            if entry.trashed {
                listed.lines.entry(id).and_modify(|line| line.1 = true);
            } else {
                listed.live.push((id, entry));
            }
        }
        Ok(listed)
    }

    pub(super) async fn entries(&mut self) -> Result<Vec<Entry>, String> {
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
        let value = self.apply(Over::line(kept), change).await?;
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
        self.apply(Over::Version, change).await
    }

    async fn stand_on(&mut self, head: &Head) -> Result<(), String> {
        self.refresh().await?;
        if let Some(named) = &head.head {
            return self.stand(named).await;
        }
        self.attach(head.session).await?;
        let current = self.envelope.as_ref().map(|envelope| envelope.at.1);
        if current != Some(head.revision) {
            return Err(MOVED.into());
        }
        Ok(())
    }

    async fn retire(&mut self, head: &Head) -> Result<(), String> {
        let same = |entry: &Entry| match head.head {
            Some(_) => entry.head == head.head,
            None => entry.head.is_none() && entry.session == head.session,
        };
        for _ in 0..TRIES {
            let mut entries = self.entries().await?.into_iter();
            let Some(entry) = entries.find(|entry| same(entry) && !entry.trashed) else {
                return Ok(());
            };
            if self.act(&entry, wire::TRASH_SESSION_INTENT).await? {
                return Ok(());
            }
        }
        Err(MOVED.into())
    }

    /// False when something arrived first, and nothing was done.
    async fn act(&mut self, entry: &Entry, intent: &str) -> Result<bool, String> {
        let action = wire::SessionsActionV1::on(entry.session);
        let payload = chirograph::wire::encode(&action).map_err(err)?;
        let sessions = self.sessions.as_ref().ok_or("refresh the domain first")?;
        let mut intent = invocation(sessions, intent, payload);
        intent.target = entry.instance;
        let result = self.door.invoke(intent).await?;
        self.refresh().await?;
        if let IntentResult::Stale { .. } = result {
            return Ok(false);
        }
        accepted(result).map(|()| true)
    }
}
