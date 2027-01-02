use super::promotion::Transfer;
use super::*;
use crate::domain_client::split;
use kernel::graph::difference::difference;
use kernel::graph::{AttributedDelta, CapturedDelta, Graph, replay_captured_deltas_onto};
use std::path::PathBuf;

const STARTS_FRESH: [&str; 1] = ["divination"];

pub(in crate::resident_mere) struct Carried {
    sessions: Vec<Line>,
    media: Transfer,
}

struct Line {
    with_media: bool,
    id: SessionId,
    trashed: bool,
    parts: Vec<Vec<CapturedDelta>>,
}

pub(in crate::resident_mere) enum Store {
    Plain,
    Synced(Option<Box<Carried>>),
}

impl MereRoutes {
    #[cfg(test)]
    pub(crate) fn as_guest(mut self, domain: &str) -> Self {
        let inner = Arc::get_mut(&mut self.inner).expect("the routes are not shared yet");
        inner.registered.get_mut(domain).expect("registered").kind = "guest";
        self
    }

    fn carrying_mark(&self, record: &MereRecord) -> PathBuf {
        catchment::mere_dir(&self.inner.shared_root, self.persona(), record.id)
            .join("causal.carrying")
    }

    pub(in crate::resident_mere) async fn store_for(
        &self,
        record: &MereRecord,
        keys: &ReservoirCustody,
    ) -> Result<Store, String> {
        if self.homes()?.home(record)?.replication == catchment::Replication::Local {
            if self.has_causal_store(record)? {
                return Err(
                    "this store has a replicated history; reopen in its existing mode".into(),
                );
            }
            return Ok(Store::Plain);
        }
        if !self.uses_causal_store(record)? {
            return Ok(Store::Plain);
        }
        let domain = record.domain.as_str();
        let installed = self.inner.registered.get(domain);
        // Only legacy homes use the earlier fresh-start exceptions.
        // A newly opted-in home may already contain valuable local sessions.
        let chosen = record.id != MereId::derive(record.persona, &record.domain);
        let carries = (chosen && installed.is_some())
            || (installed.is_some_and(|i| i.causal_history && i.kind == "guest")
                && !STARTS_FRESH.contains(&domain));
        let mark = self.carrying_mark(record);
        let began = mark.try_exists().map_err(|e| e.to_string())?;
        if !carries || (self.has_causal_store(record)? && !began) {
            return Ok(Store::Synced(None));
        }
        let synced = self.inner.domain_transport.as_ref();
        if self
            .inner
            .served
            .lock()
            .await
            .contains_key(&record.route_key())
            || !synced.is_some_and(|(sync, _)| sync.seals().can_write())
        {
            return Ok(Store::Plain);
        }
        Ok(match self.plain_sessions(record, keys).await {
            Ok(sessions) => Store::Synced(Some(Box::new(sessions))),
            Err(reason) => {
                // The app can see the status of its own admitted domain.
                // Do not publish a validator message, path or record key.
                let message = match reason.as_str() {
                    promotion::DAMAGED => promotion::DAMAGED,
                    promotion::audio::PRACTICE => promotion::audio::PRACTICE,
                    promotion::audio::TAKE => promotion::audio::TAKE,
                    promotion::audio::LISTENING => promotion::audio::LISTENING,
                    promotion::OFFLINE => promotion::OFFLINE,
                    _ => {
                        "Sync blocked: the owner cannot carry every session and its required files."
                    },
                };
                self.inner
                    .carry_failures
                    .lock()
                    .await
                    .insert(record.id, message);
                if began {
                    return Err(reason);
                }
                tracing::warn!(domain, %reason, "this domain stays unsynced: its sessions cannot be carried over");
                Store::Plain
            },
        })
    }

    async fn plain_sessions(
        &self,
        record: &MereRecord,
        keys: &ReservoirCustody,
    ) -> Result<Carried, String> {
        let scoped = match self.domain_vault(record.domain.as_str(), record.vault)? {
            Some((id, vault)) => keys.with_domain_vault(id, &vault)?,
            None => keys.clone(),
        };
        // Fail closed for a new owner until its validated file slots are known.
        let domain = record.domain.as_str();
        let mut media = Transfer::new(local_media::LocalMedia::new(
            &self.inner.shared_root,
            &scoped,
            record.id,
        ));
        let bodies = catchment::mere_dir(&self.inner.shared_root, record.persona, record.id)
            .join(local_media::DIRECTORY);
        if !crate::sync::domain_graph::references::supported(domain)
            && bodies.try_exists().map_err(|e| e.to_string())?
        {
            use muniment::Backend;
            let held = DirectoryBackend::open(&bodies).map_err(|e| e.to_string())?;
            if !held.list("").await.map_err(|e| e.to_string())?.is_empty() {
                return Err("Device-only bodies require their owner's transfer before carrying this history.".into());
            }
        }
        let backend = scoped.open_sessions(&self.inner.shared_root, record.id)?;
        let plain = MereSessions::new(backend);
        let mut sessions = Vec::new();
        let installed = &self.inner.registered[domain];
        let admission = installed
            .admission
            .as_ref()
            .map(|build| build(self.inner.profile_lookup.clone()));
        for manifest in plain.list().await.map_err(|e| e.to_string())? {
            let id = manifest.session_id;
            let session = plain.open(id).await.map_err(|e| e.to_string())?;
            let graph = session.graph().clone();
            let mut reached = Graph::new();
            let edits = difference(&reached, &graph).edits;
            // Check the same owner-valid write boundaries before a first
            // Mint. A late bad session must not strand earlier sessions.
            (installed.validator)(None, &graph)?;
            let parts: Vec<_> = split(&reached, edits, Some(&installed.validator))?
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect();
            for part in &parts {
                let mut next = reached.clone();
                replay_captured_deltas_onto(&mut next, part.clone());
                (installed.validator)(Some(&reached), &next)?;
                if let Some(check) = &admission {
                    check(&reached, &next)?;
                }
                reached = next;
            }
            if !difference(&reached, &graph).edits.is_empty() {
                return Err(format!(
                    "session {} could not be described as edits",
                    id.as_uuid()
                ));
            }
            sessions.push(Line {
                with_media: media.include(record, &graph)?,
                id,
                trashed: manifest.trashed.is_some(),
                parts,
            });
        }
        media.check(self).await?;
        Ok(Carried { sessions, media })
    }

    pub(super) fn begin_carrying(&self, record: &MereRecord) -> Result<(), String> {
        let mark = self.carrying_mark(record);
        std::fs::create_dir_all(mark.parent().ok_or("the domain has no folder")?)
            .and_then(|()| std::fs::File::create(&mark)?.sync_all())
            .map_err(|e| e.to_string())
    }

    pub(super) async fn carry(
        &self,
        record: &MereRecord,
        replica: &GraphReplica<Protected<RedbBackend>>,
        carried: Carried,
    ) -> Result<(), String> {
        let author = Author::person(record.persona.as_uuid().to_string());
        let transferred = carried.media.stage(self, replica).await?;
        for Line {
            id,
            trashed,
            parts,
            with_media,
        } in carried.sessions
        {
            let bindings = with_media.then_some(&transferred);
            let event = |bases, event| GraphRecord {
                line: id,
                bases,
                event,
            };
            if !replica.view().await?.heads.contains_key(&id) {
                replica
                    .author_carrying(event(Vec::new(), GraphLineEvent::Mint), bindings)
                    .await?;
            }
            let view = replica.view().await?;
            if view.heads[&id].len() != 1 {
                return Err("Resolve competing changes before resuming this history.".into());
            }
            let mut head = *view.heads[&id]
                .iter()
                .next()
                .ok_or("a carried session is empty")?;
            let state = &view.revisions[&head].state;
            let skip = replica
                .carried_prefix(&view, head, &parts, state.trashed)
                .await?;
            if state.trashed && (!trashed || skip != parts.len()) {
                return Err("The session moved to Trash during transfer.".into());
            }
            for part in parts.into_iter().skip(skip) {
                let entries = part.into_iter().map(|delta| AttributedDelta {
                    author: author.clone(),
                    delta,
                });
                let entries = entries.collect();
                head = replica
                    .author_carrying(
                        event(vec![head], GraphLineEvent::Edit { entries }),
                        bindings,
                    )
                    .await?;
            }
            if trashed && !state.trashed {
                replica
                    .author(event(vec![head], GraphLineEvent::Trash))
                    .await?;
            }
        }
        std::fs::remove_file(self.carrying_mark(record)).map_err(|e| e.to_string())
    }
}
