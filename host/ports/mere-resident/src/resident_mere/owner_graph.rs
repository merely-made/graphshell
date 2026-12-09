// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use super::*;
use mere_overmap::owner_window::{Focus, SavedGraph, SearchHit, graph_records};

/// One of a mere's sessions read under its owner's custody: the live
/// sessions, the one selected, and its graph.
pub struct OwnerReading {
    pub sessions: Vec<(SessionId, String)>,
    pub selected: Option<SessionId>,
    pub graph: Option<kernel::graph::Graph>,
}

/// Read barriers for the owner window's transient search results. A missing
/// source or closed custody never reuses a previous generation.
#[derive(Clone, PartialEq, Eq)]
enum SearchGeneration {
    Local {
        sessions: u64,
        hosts: Vec<(SessionId, u64, u64)>,
    },
    Replica(u64, u64),
}

#[derive(Default)]
pub struct OwnerSearch {
    query: String,
    rows: std::collections::BTreeMap<MereId, (SearchGeneration, Vec<SearchHit>)>,
}

impl MereRoutes {
    /// Search only data disclosed to the owner window; cache matches, not full records.
    pub async fn search_owner_records(
        &self,
        records: Vec<MereRecord>,
        query: &str,
        cache: &mut OwnerSearch,
    ) -> Vec<SearchHit> {
        let query = query.trim().to_lowercase();
        if cache.query != query {
            cache.rows.clear();
            cache.query = query.clone();
        }
        let mut hits = Vec::new();
        if query.is_empty() {
            return hits;
        }
        cache
            .rows
            .retain(|id, _| records.iter().any(|r| r.id == *id));
        for record in records {
            let Some(generation) = self.owner_search_generation(&record).await else {
                cache.rows.remove(&record.id);
                continue;
            };
            if let Some((stamp, found)) = cache.rows.get(&record.id)
                && stamp == &generation
            {
                hits.extend(found.iter().cloned());
                continue;
            }
            cache.rows.remove(&record.id);
            let mut rows = Vec::new();
            let Ok(first) = self.owner_graph(&record, None).await else {
                continue;
            };
            for (session, name) in &first.sessions {
                let other;
                let reading = if first.selected == Some(*session) {
                    &first
                } else {
                    let Ok(read) = self.owner_graph(&record, Some(*session)).await else {
                        continue;
                    };
                    other = read;
                    &other
                };
                let Some(graph) = &reading.graph else {
                    continue;
                };
                let focus = Focus {
                    domain: Some(record.domain.clone()),
                    mere_id: Some(record.id),
                    graph: Some(*session),
                };
                rows.extend(
                    graph_records(graph)
                        .into_iter()
                        .filter(|n| n.matches_query(&query))
                        .map(|n| SearchHit {
                            focus: focus.clone(),
                            session: name.clone(),
                            title: n.title,
                            record: n.key,
                        }),
                );
            }
            if let Some(end) = self.owner_search_generation(&record).await {
                // Opening a previously cold session can itself add a host. Only
                // cache a stable pass; a changed source is reread on the next tick.
                if end == generation {
                    hits.extend(rows.iter().cloned());
                    cache.rows.insert(record.id, (end, rows));
                }
            }
        }
        hits
    }

    pub(crate) async fn check_owner_readable(&self, record: &MereRecord) -> Result<(), String> {
        self.owner_search_generation(record)
            .await
            .map(|_| ())
            .ok_or_else(|| "The invited mere is locked or unavailable.".into())
    }

    async fn owner_search_generation(&self, record: &MereRecord) -> Option<SearchGeneration> {
        if record.persona != self.persona()
            || record.id != MereId::derive(record.persona, &record.domain)
        {
            return None;
        }
        let domain = record.domain.as_str();
        let local = self.inner.served.lock().await.get(domain).cloned();
        if let Some(shared) = local {
            if shared.mere != record.id || shared.persona != record.persona {
                return None;
            }
            shared.custody.writable().ok()?;
            let live = shared.hosts.lock().await.clone();
            let mut hosts = Vec::with_capacity(live.len());
            for (session, host) in live {
                let host = host.lock().await;
                hosts.push((
                    session,
                    host.projection_epoch().0,
                    host.projection_revision().0,
                ));
            }
            hosts.sort_by_key(|(s, _, _)| *s);
            shared.custody.writable().ok()?;
            return Some(SearchGeneration::Local {
                sessions: shared.lifecycle.load(std::sync::atomic::Ordering::SeqCst),
                hosts,
            });
        }
        let replica = self.inner.causal_served.lock().await.get(domain).cloned()?;
        replica.check_access().ok()?;
        let (data, seals) = replica.generation();
        Some(SearchGeneration::Replica(data, seals))
    }

    /// Check the direct application grant before constructing an owner handoff.
    pub async fn turnstone_destination(
        &self,
        record: &MereRecord,
        session: Option<SessionId>,
        node: Option<uuid::Uuid>,
    ) -> Result<String, String> {
        let mut address = format!("mere://resident/{}@{}", record.domain, record.id);
        if let Some(session) = session {
            let reading = self.owner_graph(record, Some(session)).await?;
            address.push_str(&format!("/{}", session.as_uuid()));
            if let Some(node) = node {
                if !reading
                    .graph
                    .is_some_and(|graph| graph.get_node_key_by_id(node).is_some())
                {
                    return Err("The selected record is no longer in this graph.".into());
                }
                address.push_str(&format!("#{node}"));
            }
        } else if node.is_some() {
            return Err("The selected record has no session.".into());
        }
        // Check the grant after all awaited graph reads, immediately before handoff.
        let permitted = self.owner_panel_apps(record).await?;
        if !permitted
            .iter()
            .any(|r| r.application == "turnstone" && r.explicit)
        {
            return Err("Turnstone does not have direct access to this mere.".into());
        }
        Ok(address)
    }

    /// The saved-graph reading an invited peer is sent.
    pub async fn owner_saved_graph(
        &self,
        mere: &MereRecord,
        selection: Option<SessionId>,
    ) -> Result<SavedGraph, String> {
        let reading = self.owner_graph(mere, selection).await?;
        let mut saved = SavedGraph {
            sessions: reading.sessions,
            selected: reading.selected,
            ..SavedGraph::default()
        };
        if let Some(graph) = &reading.graph {
            saved.read_nodes(graph);
        }
        Ok(saved)
    }

    /// Read an existing session under its owner's custody. Never ensure a mere,
    /// mint a session, attach an application, or publish an application grant.
    pub async fn owner_graph(
        &self,
        mere: &MereRecord,
        selection: Option<SessionId>,
    ) -> Result<OwnerReading, String> {
        if mere.persona != self.persona() || mere.id != MereId::derive(mere.persona, &mere.domain) {
            return Err("The selected mere has changed.".into());
        }
        let domain = mere.domain.as_str();
        let mut reading = OwnerReading {
            sessions: Vec::new(),
            selected: None,
            graph: None,
        };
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
                reading.graph = Some(host.lock().await.graph().clone());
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
                reading.graph = Some(view.revisions[&lines[&id].1].state.graph.clone());
            }
            replica.check_access()?;
        }
        Ok(reading)
    }
}

fn selected(
    reading: &OwnerReading,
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
