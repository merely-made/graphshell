// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! Network work must not hold the private window's event loop. Replacing a
//! query or leaving a graph drops its task and its right to deliver a result.
use mere_overmap::owner_window::{Focus, Frame, SearchHit};
use mere_resident::remote_search::RemoteSearch;
use std::sync::Arc;
use tokio::task::JoinHandle;

pub(super) struct Task<T>(Option<JoinHandle<T>>);
impl<T> Default for Task<T> {
    fn default() -> Self {
        Self(None)
    }
}
impl<T> Drop for Task<T> {
    fn drop(&mut self) {
        self.cancel();
    }
}
impl<T> Task<T> {
    pub fn cancel(&mut self) {
        if let Some(job) = self.0.take() {
            job.abort();
        }
    }
    pub fn busy(&self) -> bool {
        self.0.is_some()
    }
    pub async fn finish(&mut self) -> Result<T, String> {
        let Some(handle) = self.0.as_mut() else {
            return std::future::pending().await;
        };
        let result = handle.await.map_err(|e| e.to_string());
        self.0 = None;
        result
    }
}
impl<T: Send + 'static> Task<T> {
    pub fn start(&mut self, work: impl Future<Output = T> + Send + 'static) {
        self.cancel();
        self.0 = Some(tokio::spawn(work));
    }
}
pub(super) struct Lease {
    pub reservoir: String,
    query: String,
    keys: Vec<String>,
    checked: tokio::time::Instant,
}
pub(super) type Matches = (Option<Frame>, Option<Lease>);
impl Lease {
    pub fn due(&self) -> bool {
        self.checked.elapsed() >= std::time::Duration::from_secs(5)
    }
    pub fn lost(&self) -> Frame {
        Frame::RemoteMatches {
            source: self.reservoir.clone(),
            query: self.query.clone(),
            hits: Err("Invitation unavailable.".into()),
        }
    }
    pub async fn verify(mut self, service: Arc<RemoteSearch>) -> Matches {
        for key in &self.keys {
            if service.verify(key).await.is_err() {
                return (Some(self.lost()), None);
            }
        }
        self.checked = tokio::time::Instant::now();
        (None, Some(self))
    }
}
pub(super) async fn search(
    service: Option<Arc<RemoteSearch>>,
    source: String,
    query: String,
) -> Matches {
    let hits = match service {
        Some(r) => r.search_reservoir(&source, &query).await,
        None => Err("Remote reservoir unavailable.".into()),
    };
    let lease = hits.as_deref().ok().filter(|rows| !rows.is_empty()).map(
        |rows: &[(String, SearchHit)]| Lease {
            reservoir: source.clone(),
            query: query.clone(),
            checked: tokio::time::Instant::now(),
            keys: rows
                .iter()
                .map(|(key, _)| key.clone())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect(),
        },
    );
    (
        Some(Frame::RemoteMatches {
            source,
            query,
            hits,
        }),
        lease,
    )
}
pub(super) async fn graph(service: Arc<RemoteSearch>, source: String, mut focus: Focus) -> Frame {
    let reading = service.graph(&source, &focus).await;
    if let Ok(saved) = &reading {
        focus.graph = saved.selected;
    }
    Frame::RemoteGraph {
        source,
        focus,
        reading,
    }
}
