use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::{
    EngineRevision, ProjectionDiff, ProjectionSession, ProjectionSnapshot, Revision, SceneEpoch,
    validate_presentation,
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectionAck {
    pub session: ProjectionSession,
    pub epoch: SceneEpoch,
    pub revision: Revision,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeRequest {
    pub session: ProjectionSession,
    pub epoch: SceneEpoch,
    pub revision: Revision,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine_revision: Option<EngineRevision>,
}

impl ResumeRequest {
    pub fn new(session: ProjectionSession, epoch: SceneEpoch, revision: Revision) -> Self {
        Self {
            session,
            epoch,
            revision,
            engine_revision: None,
        }
    }

    pub fn with_engine(mut self, engine_revision: Option<EngineRevision>) -> Self {
        self.engine_revision = engine_revision;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ResumeReply {
    Current(ProjectionAck),
    Diffs(#[serde(with = "crate::envelope::diffs")] Vec<ProjectionDiff>),
    Snapshot(#[serde(with = "crate::envelope::keyframe")] Box<ProjectionSnapshot>),
}

pub fn keyframe_reply(request: &ResumeRequest, keyframe: ProjectionSnapshot) -> ResumeReply {
    if request.epoch == keyframe.scene.epoch
        && request.revision == keyframe.scene.revision
        && request.engine_revision == keyframe.scene.engine_revision
    {
        ResumeReply::Current(ProjectionAck {
            session: keyframe.session,
            epoch: keyframe.scene.epoch,
            revision: keyframe.scene.revision,
        })
    } else {
        ResumeReply::Snapshot(Box::new(keyframe))
    }
}

pub const RETAINED_DELTAS: usize = 64;

#[derive(Clone, Copy, Debug)]
pub struct WireSize {
    pub keyframe: fn(&ProjectionSnapshot) -> usize,
    pub delta: fn(&ProjectionDiff) -> usize,
}

impl Default for WireSize {
    fn default() -> Self {
        Self {
            keyframe: |snapshot| crate::envelope::sealed_size(snapshot).unwrap_or(usize::MAX),
            delta: |diff| crate::envelope::sealed_size(diff).unwrap_or(usize::MAX),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advance {
    Unchanged,
    Retained,
    Restarted,
    RevisionConflict,
}

#[derive(Clone, Debug)]
struct Retained {
    diff: ProjectionDiff,
    bytes: usize,
}

#[derive(Clone, Debug)]
pub struct DeltaRetention {
    held: Option<ProjectionSnapshot>,
    deltas: VecDeque<Retained>,
    bytes: usize,
    keyframe_bytes: usize,
    capacity: usize,
    size: WireSize,
}

impl Default for DeltaRetention {
    fn default() -> Self {
        Self::new(RETAINED_DELTAS, WireSize::default())
    }
}

impl DeltaRetention {
    pub fn new(capacity: usize, size: WireSize) -> Self {
        Self {
            held: None,
            deltas: VecDeque::new(),
            bytes: 0,
            keyframe_bytes: 0,
            capacity,
            size,
        }
    }

    pub fn keyframe(&self) -> Option<&ProjectionSnapshot> {
        self.held.as_ref()
    }

    pub fn retained(&self) -> impl Iterator<Item = &ProjectionDiff> {
        self.deltas.iter().map(|retained| &retained.diff)
    }

    pub fn len(&self) -> usize {
        self.deltas.len()
    }

    pub fn is_empty(&self) -> bool {
        self.deltas.is_empty()
    }

    pub fn bytes(&self) -> (usize, usize) {
        (self.bytes, self.keyframe_bytes)
    }

    pub fn advance(&mut self, built: ProjectionSnapshot) -> Advance {
        let Some(held) = self.held.as_mut() else {
            return self.restart(built);
        };
        if built.session != held.session || built.scene.epoch != held.scene.epoch {
            return self.restart(built);
        }
        let same_header = built.version == held.version && built.cache_policy == held.cache_policy;
        if built.scene.revision <= held.scene.revision {
            return if built.scene.revision == held.scene.revision
                && same_header
                && built.scene.engine_revision == held.scene.engine_revision
                && held.presentation.changes_to(&built.presentation).is_empty()
                && held
                    .scene
                    .operations_to(&built.scene)
                    .is_some_and(|ops| ops.is_empty())
            {
                Advance::Unchanged
            } else {
                Advance::RevisionConflict
            };
        }
        if !same_header {
            return self.restart(built);
        }
        let presentation = held.presentation.changes_to(&built.presentation);
        let Some(scene) = held.scene.diff_to(&built.scene) else {
            return self.restart(built);
        };
        let diff = ProjectionDiff {
            version: held.version,
            session: held.session.clone(),
            scene,
            presentation,
            status: None,
        };
        let applied = held.scene.apply_diff_staged(&diff.scene).is_ok() && {
            held.presentation.apply_changes(&diff.presentation);
            validate_presentation(&held.scene, &held.presentation).is_ok()
        };
        if !applied {
            return self.restart(built);
        }
        self.keyframe_bytes = (self.size.keyframe)(held);
        let bytes = (self.size.delta)(&diff);
        self.bytes = self.bytes.saturating_add(bytes);
        self.deltas.push_back(Retained { diff, bytes });
        while self.deltas.len() > self.capacity || self.bytes > self.keyframe_bytes {
            let Some(evicted) = self.deltas.pop_front() else {
                break;
            };
            self.bytes -= evicted.bytes;
        }
        Advance::Retained
    }

    fn restart(&mut self, built: ProjectionSnapshot) -> Advance {
        self.keyframe_bytes = (self.size.keyframe)(&built);
        self.held = Some(built);
        self.deltas.clear();
        self.bytes = 0;
        Advance::Restarted
    }

    pub fn resume(&self, request: &ResumeRequest) -> Option<ResumeReply> {
        let held = self.held.as_ref()?;
        if request.session != held.session {
            return None;
        }
        let at_head = request.epoch == held.scene.epoch
            && request.revision == held.scene.revision
            && request.engine_revision == held.scene.engine_revision;
        if at_head {
            return Some(ResumeReply::Current(ProjectionAck {
                session: held.session.clone(),
                epoch: held.scene.epoch,
                revision: held.scene.revision,
            }));
        }
        Some(match self.suffix(request, held) {
            Some(diffs) => ResumeReply::Diffs(diffs),
            None => ResumeReply::Snapshot(Box::new(held.clone())),
        })
    }

    fn suffix(
        &self,
        request: &ResumeRequest,
        held: &ProjectionSnapshot,
    ) -> Option<Vec<ProjectionDiff>> {
        if request.epoch != held.scene.epoch {
            return None;
        }
        let start = self
            .deltas
            .iter()
            .position(|retained| retained.diff.scene.base == request.revision)?;
        let mut revision = request.revision;
        let mut engine = &request.engine_revision;
        for retained in self.deltas.range(start..) {
            let scene = &retained.diff.scene;
            if scene.epoch != request.epoch
                || scene.base != revision
                || &scene.base_engine != engine
                || scene.revision <= scene.base
            {
                return None;
            }
            revision = scene.revision;
            engine = &scene.engine_revision;
        }
        (revision == held.scene.revision && engine == &held.scene.engine_revision).then(|| {
            self.deltas
                .range(start..)
                .map(|retained| retained.diff.clone())
                .collect()
        })
    }
}

#[cfg(test)]
#[path = "resume_tests.rs"]
mod tests;
