//! Saving while the person's other machines edit too. A save belongs to the version it was made from,
//! so an edit that arrives elsewhere in the domain only means asking again.

use super::*;

/// How often to ask again when something arrived in between.
pub(super) const TRIES: usize = 8;

/// What a save takes the place of.
pub(super) enum Over {
    /// The attached version.
    Version,
    /// Every one of these versions of a session, which are all the caller has seen.
    Versions(BTreeSet<String>),
}

impl Over {
    pub fn line(line: &Line) -> Self {
        match line.heads.as_slice() {
            [_] => Self::Version,
            heads => Self::Versions(heads.iter().filter_map(|head| head.head.clone()).collect()),
        }
    }
}

impl<D: DomainDoor> DomainClient<D> {
    fn head(&self) -> Option<String> {
        self.envelope.as_ref()?.head.clone()
    }

    /// The attached session's versions, as last read.
    pub(super) async fn versions(&mut self) -> Result<BTreeSet<String>, String> {
        if !self.concurrent() {
            return Ok(self.head().into_iter().collect());
        }
        let attached = self.envelope.as_ref().map(|stood| stood.session);
        let entries = self.entries().await?;
        let line = entries.iter().find(|entry| Some(entry.session) == attached);
        let line = line.map(Entry::id);
        let live = entries.into_iter().filter(|entry| !entry.trashed && Some(entry.id()) == line);
        Ok(live.filter_map(|entry| entry.head).collect())
    }

    /// Attaches this version, whatever its session is listed as by now.
    pub(super) async fn stand(&mut self, head: &str) -> Result<(), String> {
        for _ in 0..TRIES {
            if self.head().as_deref() == Some(head) {
                return Ok(());
            }
            let mut entries = self.entries().await?.into_iter();
            let entry = entries.find(|entry| !entry.trashed && entry.head.as_deref() == Some(head));
            self.attach(entry.ok_or(MOVED)?.session).await?;
        }
        Err(MOVED.into())
    }

    pub(super) async fn submit(
        &mut self,
        mut over: Over,
        base: &Graph,
        steps: Vec<CapturedDelta>,
    ) -> Result<(), String> {
        let mut parts = batches::split(base, steps, self.check.as_ref())?;
        let last = parts.pop().unwrap_or_default();
        for part in parts {
            let from = self.head();
            let made = self.send(wire::APPLY_EDITS_INTENT, &over, part).await?;
            let Some(from) = from else { continue };
            let made = made.ok_or(MOVED)?;
            if let Over::Versions(seen) = &mut over {
                seen.remove(&from);
                seen.insert(made);
            }
        }
        let intent = match over {
            Over::Version => wire::APPLY_EDITS_INTENT,
            Over::Versions(_) => wire::RESOLVE_HEADS_INTENT,
        };
        self.send(intent, &over, last).await.map(drop)
    }

    /// Saves over the attached version and stays on what it made, which it names. It names nothing when
    /// another machine's edit to this session arrived too soon to tell them apart, or versions have no names.
    async fn send(
        &mut self,
        intent: &str,
        over: &Over,
        steps: Vec<CapturedDelta>,
    ) -> Result<Option<String>, String> {
        for _ in 0..TRIES {
            let stood = self.envelope.clone().ok_or("no session is attached")?;
            let before = self.versions().await?;
            if matches!(over, Over::Versions(seen) if *seen != before) {
                return Err(MOVED.into());
            }
            let projection = self.projection.as_ref().ok_or("no graph projection")?;
            let edits = wire::ApplyEditsV1::checked(stood.at.1, steps.clone());
            let payload = chirograph::wire::encode(&edits).map_err(err)?;
            let result = self.door.invoke(invocation(projection, intent, payload)).await?;
            if let IntentResult::Stale { .. } = result {
                let head = stood.head.ok_or(MOVED)?;
                self.refresh().await?;
                self.stand(&head).await?;
                continue;
            }
            accepted(result)?;
            self.refresh().await?;
            let now = self.versions().await?;
            let mut made = now.difference(&before);
            let (Some(ours), None) = (made.next(), made.next()) else {
                return Ok(None);
            };
            return match self.stand(ours).await {
                Err(reason) if reason == MOVED => Ok(None),
                stood => stood.map(|()| Some(ours.clone())),
            };
        }
        Err(MOVED.into())
    }
}
