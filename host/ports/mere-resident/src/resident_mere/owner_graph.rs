// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use super::*;
use mere_overmap::owner_window::SavedGraph;

impl MereRoutes {
    /// Read an existing session under its owner's custody. Never ensure a mere,
    /// mint a session, attach an application, or publish an application grant.
    pub async fn owner_saved_graph(
        &self,
        mere: &MereRecord,
        selection: Option<SessionId>,
    ) -> Result<SavedGraph, String> {
        if mere.persona != self.persona() || mere.id != MereId::derive(mere.persona, &mere.domain) {
            return Err("The selected mere has changed.".into());
        }
        let domain = mere.domain.as_str();
        let mut reading = SavedGraph::default();
        let shared = self.inner.served.lock().await.get(domain).cloned();
        if let Some(shared) = shared {
            if shared.mere != mere.id || shared.persona != mere.persona {
                return Err("The selected mere has changed.".into());
            }
            shared.custody.writable()?;
            let mut sessions = shared.sessions().list().await.map_err(|e| e.to_string())?;
            sessions.retain(|m| m.trashed.is_none());
            sessions.sort_by_key(|m| (std::cmp::Reverse(m.updated_at), m.session_id));
            reading.sessions = sessions
                .into_iter()
                .map(|m| {
                    (
                        m.session_id,
                        m.display_name
                            .unwrap_or_else(|| m.session_id.as_uuid().to_string()),
                    )
                })
                .collect();
            reading.selected = selected(&reading, selection)?;
            if let Some(id) = reading.selected {
                let host = shared.host(id).await?;
                reading.read_nodes(host.lock().await.graph());
            }
            shared.custody.writable()?;
        } else {
            let replica = self
                .inner
                .causal_served
                .lock()
                .await
                .get(domain)
                .cloned()
                .ok_or("This mere is unavailable.")?;
            replica.check_access()?;
            let view = replica.view().await.map_err(|e| e.to_string())?;
            let lines = causal_endpoint::lines(&view);
            for (id, (_, head)) in &lines {
                if !view.revisions[head].state.trashed {
                    reading.sessions.push((*id, id.as_uuid().to_string()));
                }
            }
            reading.selected = selected(&reading, selection)?;
            if let Some(id) = reading.selected {
                reading.read_nodes(&view.revisions[&lines[&id].1].state.graph);
            }
            replica.check_access()?;
        }
        Ok(reading)
    }
}

fn selected(
    reading: &SavedGraph,
    requested: Option<SessionId>,
) -> Result<Option<SessionId>, String> {
    if let Some(id) = requested {
        if !reading
            .sessions
            .iter()
            .any(|(candidate, _)| *candidate == id)
        {
            return Err("This saved session is no longer available.".into());
        }
        return Ok(Some(id));
    }
    Ok(reading.sessions.first().map(|(id, _)| *id))
}
