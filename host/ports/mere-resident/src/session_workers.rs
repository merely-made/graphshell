use std::collections::HashMap;

use pandect::{GraphSessionManifest, SessionId};
use serde::{Deserialize, Serialize};

pub const ACTIVE_WORKERS_KEY: &str = "active_workers";
pub const POLICY_KEY: &str = "policy";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkerKind {
    #[default]
    None,
    FetcherPool,
    Embedder,
    Indexer,
    IntelligenceSignalProducer,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPolicy {
    #[serde(default)]
    pub overrides: Vec<SessionPolicyOverride>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPolicyOverride {}


pub fn active_workers(manifest: &GraphSessionManifest) -> Vec<WorkerKind> {
    manifest
        .extension_get(ACTIVE_WORKERS_KEY)
        .unwrap_or_default()
}

pub fn set_active_workers(manifest: &mut GraphSessionManifest, workers: &[WorkerKind]) {
    if workers.is_empty() {
        manifest.extension.remove(ACTIVE_WORKERS_KEY);
    } else {
        manifest
            .extension_set(ACTIVE_WORKERS_KEY, &workers)
            .expect("worker kinds serialize");
    }
}

pub fn session_policy(manifest: &GraphSessionManifest) -> SessionPolicy {
    manifest.extension_get(POLICY_KEY).unwrap_or_default()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WorkerHandle(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerState {
    Running,
    Stopping,
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerStatus {
    pub session_id: SessionId,
    pub handle: WorkerHandle,
    pub kind: WorkerKind,
    pub state: WorkerState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerStartError {
    Unsupported,
    AlreadyRunning,
    ResourceUnavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerStopError {
    UnknownHandle,
}

pub trait SessionServiceRunner {
    fn start_worker(
        &mut self,
        session_id: SessionId,
        kind: WorkerKind,
    ) -> Result<WorkerHandle, WorkerStartError>;

    fn stop_worker(&mut self, handle: WorkerHandle) -> Result<(), WorkerStopError>;

    fn workers_for(&self, session_id: SessionId) -> Vec<WorkerStatus>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct NullRunner;

impl SessionServiceRunner for NullRunner {
    fn start_worker(
        &mut self,
        _session_id: SessionId,
        _kind: WorkerKind,
    ) -> Result<WorkerHandle, WorkerStartError> {
        Err(WorkerStartError::Unsupported)
    }

    fn stop_worker(&mut self, _handle: WorkerHandle) -> Result<(), WorkerStopError> {
        Err(WorkerStopError::UnknownHandle)
    }

    fn workers_for(&self, _session_id: SessionId) -> Vec<WorkerStatus> {
        Vec::new()
    }
}

#[derive(Clone, Debug, Default)]
pub struct InMemoryRunner {
    next_handle: u64,
    workers: HashMap<WorkerHandle, WorkerStatus>,
    supported_kinds: std::collections::HashSet<WorkerKind>,
}

impl InMemoryRunner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_supported(mut self, kind: WorkerKind) -> Self {
        self.supported_kinds.insert(kind);
        self
    }

    pub fn knows(&self, handle: WorkerHandle) -> bool {
        self.workers.contains_key(&handle)
    }
}

impl SessionServiceRunner for InMemoryRunner {
    fn start_worker(
        &mut self,
        session_id: SessionId,
        kind: WorkerKind,
    ) -> Result<WorkerHandle, WorkerStartError> {
        if !self.supported_kinds.contains(&kind) {
            return Err(WorkerStartError::Unsupported);
        }
        self.next_handle += 1;
        let handle = WorkerHandle(self.next_handle);
        self.workers.insert(
            handle,
            WorkerStatus {
                session_id,
                handle,
                kind,
                state: WorkerState::Running,
            },
        );
        Ok(handle)
    }

    fn stop_worker(&mut self, handle: WorkerHandle) -> Result<(), WorkerStopError> {
        if self.workers.remove(&handle).is_none() {
            return Err(WorkerStopError::UnknownHandle);
        }
        Ok(())
    }

    fn workers_for(&self, session_id: SessionId) -> Vec<WorkerStatus> {
        let mut out: Vec<WorkerStatus> = self
            .workers
            .values()
            .filter(|w| w.session_id == session_id)
            .cloned()
            .collect();
        out.sort_by_key(|w| w.handle);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn session(idx: u128) -> SessionId {
        SessionId(Uuid::from_u128(idx))
    }

    #[test]
    fn null_runner_rejects_everything() {
        let mut runner = NullRunner;
        assert_eq!(
            runner.start_worker(session(1), WorkerKind::FetcherPool),
            Err(WorkerStartError::Unsupported)
        );
        assert_eq!(
            runner.stop_worker(WorkerHandle(0)),
            Err(WorkerStopError::UnknownHandle)
        );
        assert!(runner.workers_for(session(1)).is_empty());
    }

    #[test]
    fn in_memory_runner_supports_explicitly_declared_kinds() {
        let mut runner = InMemoryRunner::new().with_supported(WorkerKind::FetcherPool);
        let h = runner
            .start_worker(session(1), WorkerKind::FetcherPool)
            .expect("FetcherPool is supported");
        assert!(runner.knows(h));
        assert_eq!(
            runner.start_worker(session(1), WorkerKind::Indexer),
            Err(WorkerStartError::Unsupported),
            "Indexer wasn't declared supported"
        );
    }

    #[test]
    fn start_then_stop_releases_handle() {
        let mut runner = InMemoryRunner::new().with_supported(WorkerKind::Embedder);
        let h = runner
            .start_worker(session(1), WorkerKind::Embedder)
            .unwrap();
        assert!(runner.knows(h));
        runner.stop_worker(h).unwrap();
        assert!(!runner.knows(h));
        assert!(runner.workers_for(session(1)).is_empty());
    }

    #[test]
    fn stop_unknown_handle_errors_cleanly() {
        let mut runner = InMemoryRunner::new();
        assert_eq!(
            runner.stop_worker(WorkerHandle(9999)),
            Err(WorkerStopError::UnknownHandle)
        );
    }

    #[test]
    fn workers_for_filters_by_session() {
        let mut runner = InMemoryRunner::new()
            .with_supported(WorkerKind::FetcherPool)
            .with_supported(WorkerKind::Indexer);
        let h1 = runner
            .start_worker(session(1), WorkerKind::FetcherPool)
            .unwrap();
        let h2 = runner
            .start_worker(session(2), WorkerKind::Indexer)
            .unwrap();
        let h3 = runner
            .start_worker(session(1), WorkerKind::Indexer)
            .unwrap();

        let s1 = runner.workers_for(session(1));
        assert_eq!(s1.len(), 2);
        assert!(
            s1.iter()
                .any(|w| w.handle == h1 && w.kind == WorkerKind::FetcherPool)
        );
        assert!(
            s1.iter()
                .any(|w| w.handle == h3 && w.kind == WorkerKind::Indexer)
        );

        let s2 = runner.workers_for(session(2));
        assert_eq!(s2.len(), 1);
        assert_eq!(s2[0].handle, h2);
    }

    #[test]
    fn two_sessions_can_run_the_same_kind() {
        let mut runner = InMemoryRunner::new().with_supported(WorkerKind::FetcherPool);
        let h1 = runner
            .start_worker(session(1), WorkerKind::FetcherPool)
            .unwrap();
        let h2 = runner
            .start_worker(session(2), WorkerKind::FetcherPool)
            .unwrap();
        assert_ne!(h1, h2);
        assert_eq!(runner.workers_for(session(1)).len(), 1);
        assert_eq!(runner.workers_for(session(2)).len(), 1);
    }

    #[test]
    fn worker_status_carries_state_running_after_start() {
        let mut runner = InMemoryRunner::new().with_supported(WorkerKind::Embedder);
        let h = runner
            .start_worker(session(1), WorkerKind::Embedder)
            .unwrap();
        let status = runner.workers_for(session(1))[0].clone();
        assert_eq!(status.handle, h);
        assert_eq!(status.state, WorkerState::Running);
        assert_eq!(status.kind, WorkerKind::Embedder);
        assert_eq!(status.session_id, session(1));
    }

    #[test]
    fn worker_kind_serde_round_trips_for_every_variant() {
        for kind in [
            WorkerKind::None,
            WorkerKind::FetcherPool,
            WorkerKind::Embedder,
            WorkerKind::Indexer,
            WorkerKind::IntelligenceSignalProducer,
        ] {
            let json = serde_json::to_string(&kind).unwrap();
            let back: WorkerKind = serde_json::from_str(&json).unwrap();
            assert_eq!(back, kind, "WorkerKind::{kind:?} did not round-trip");
        }
    }

    #[test]
    fn declared_workers_ride_the_manifest_extension() {
        let mut manifest =
            GraphSessionManifest::new(session(1), pandect::GraphId::from_uuid(Uuid::from_u128(2)));
        assert!(active_workers(&manifest).is_empty());
        set_active_workers(&mut manifest, &[WorkerKind::FetcherPool, WorkerKind::Indexer]);
        let stored: GraphSessionManifest =
            serde_json::from_value(serde_json::to_value(&manifest).unwrap()).unwrap();
        assert_eq!(
            active_workers(&stored),
            vec![WorkerKind::FetcherPool, WorkerKind::Indexer]
        );
        assert_eq!(session_policy(&stored), SessionPolicy::default());
        set_active_workers(&mut manifest, &[]);
        assert!(manifest.extension.is_empty());
    }
}
