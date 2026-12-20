use sceno::{
    Backdrop, Fold, InstanceId, ProjectedItem, Rect, Region, RoutedRelation, SourceIx, SourceRef,
    Space, SpaceId, StandIn,
};
use serde::{Deserialize, Serialize};

use crate::{
    BackdropId, EngineRevision, FoldId, RegionId, RelationId, Revision, SceneEpoch, SceneSnapshot,
    SnapshotError,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneDiff {
    pub epoch: SceneEpoch,
    pub base: Revision,
    pub revision: Revision,
    pub operations: Vec<SceneOp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_engine: Option<EngineRevision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine_revision: Option<EngineRevision>,
}

impl SceneDiff {
    pub fn new(
        epoch: SceneEpoch,
        base: Revision,
        revision: Revision,
        operations: Vec<SceneOp>,
    ) -> Self {
        Self {
            epoch,
            base,
            revision,
            operations,
            base_engine: None,
            engine_revision: None,
        }
    }

    pub fn with_engine(mut self, base: EngineRevision, target: EngineRevision) -> Self {
        self.base_engine = Some(base);
        self.engine_revision = Some(target);
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum SceneOp {
    AddSource {
        index: SourceIx,
        value: SourceRef,
    },
    UpdateSource {
        index: SourceIx,
        value: SourceRef,
    },
    TombstoneSource {
        index: SourceIx,
    },
    AddSpace {
        index: SpaceId,
        value: Space,
    },
    UpdateSpace {
        index: SpaceId,
        value: Space,
    },
    TombstoneSpace {
        index: SpaceId,
    },
    AddBackdrop {
        index: BackdropId,
        value: Backdrop,
    },
    UpdateBackdrop {
        index: BackdropId,
        value: Backdrop,
    },
    TombstoneBackdrop {
        index: BackdropId,
    },
    AddItem {
        index: InstanceId,
        value: ProjectedItem,
        order: i32,
    },
    UpdateItem {
        index: InstanceId,
        value: ProjectedItem,
    },
    TombstoneItem {
        index: InstanceId,
    },
    SetItemLayer {
        index: InstanceId,
        layer: i16,
    },
    SetItemOrder {
        index: InstanceId,
        order: i32,
    },
    AddRelation {
        index: RelationId,
        value: RoutedRelation,
    },
    UpdateRelation {
        index: RelationId,
        value: RoutedRelation,
    },
    TombstoneRelation {
        index: RelationId,
    },
    AddRegion {
        index: RegionId,
        value: Region,
    },
    UpdateRegion {
        index: RegionId,
        value: Region,
    },
    TombstoneRegion {
        index: RegionId,
    },
    AddFold {
        index: FoldId,
        value: Fold,
    },
    UpdateFold {
        index: FoldId,
        value: Fold,
    },
    SetFoldStandIn {
        index: FoldId,
        stand_in: StandIn,
    },
    TombstoneFold {
        index: FoldId,
    },
    SetRelationConstraints {
        reports: Vec<sceno::RelationConstraintReport>,
        order: Vec<InstanceId>,
    },
    SetFrame {
        frame: Option<sceno::SceneFrame>,
    },
    SetBounds {
        bounds: Rect,
    },
    SetGeneration {
        generation: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApplyOutcome {
    Applied,
    AlreadyApplied,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffError {
    WrongEpoch {
        current: SceneEpoch,
        received: SceneEpoch,
    },
    MissingBase {
        current: Revision,
        required: Revision,
    },
    InvalidRevision {
        base: Revision,
        revision: Revision,
    },
    Diverged {
        held: Option<EngineRevision>,
        named: Option<EngineRevision>,
    },
    InvalidOperation(String),
    InvalidSnapshot(SnapshotError),
}

impl SceneSnapshot {
    pub fn apply_diff(&mut self, diff: &SceneDiff) -> Result<ApplyOutcome, DiffError> {
        if self.check_diff(diff)? == ApplyOutcome::AlreadyApplied {
            return Ok(ApplyOutcome::AlreadyApplied);
        }
        let mut next = self.clone();
        next.apply_checked(diff)?;
        *self = next;
        Ok(ApplyOutcome::Applied)
    }

    pub fn apply_diff_staged(&mut self, diff: &SceneDiff) -> Result<ApplyOutcome, DiffError> {
        if self.check_diff(diff)? == ApplyOutcome::AlreadyApplied {
            return Ok(ApplyOutcome::AlreadyApplied);
        }
        self.apply_checked(diff)?;
        Ok(ApplyOutcome::Applied)
    }

    fn check_diff(&self, diff: &SceneDiff) -> Result<ApplyOutcome, DiffError> {
        if self.epoch != diff.epoch {
            return Err(DiffError::WrongEpoch {
                current: self.epoch,
                received: diff.epoch,
            });
        }
        let diverged = |named: &Option<EngineRevision>| DiffError::Diverged {
            held: self.engine_revision.clone(),
            named: named.clone(),
        };
        if diff.revision <= self.revision {
            if diff.revision == self.revision
                && diff.engine_revision.is_some()
                && diff.engine_revision != self.engine_revision
            {
                return Err(diverged(&diff.engine_revision));
            }
            return Ok(ApplyOutcome::AlreadyApplied);
        }
        if diff.base != self.revision {
            return Err(DiffError::MissingBase {
                current: self.revision,
                required: diff.base,
            });
        }
        if diff.revision <= diff.base {
            return Err(DiffError::InvalidRevision {
                base: diff.base,
                revision: diff.revision,
            });
        }
        if diff.base_engine.is_some() != diff.engine_revision.is_some() {
            return operation_error("a diff names its engine revision at both ends or neither");
        }
        if diff.base_engine.is_some() && diff.base_engine != self.engine_revision {
            return Err(diverged(&diff.base_engine));
        }
        Ok(ApplyOutcome::Applied)
    }

    fn apply_checked(&mut self, diff: &SceneDiff) -> Result<(), DiffError> {
        for operation in &diff.operations {
            self.apply_operation(operation)?;
        }
        self.validate().map_err(DiffError::InvalidSnapshot)?;
        self.revision = diff.revision;
        if let Some(engine) = &diff.engine_revision {
            self.engine_revision = Some(engine.clone());
        }
        Ok(())
    }

    fn apply_operation(&mut self, operation: &SceneOp) -> Result<(), DiffError> {
        let tables = &mut self.tables;
        match operation {
            SceneOp::AddSource { index, value } => {
                append(&mut tables.sources, index.0, value.clone(), "source")
            },
            SceneOp::UpdateSource { index, value } => {
                update(&mut tables.sources, index.0, value.clone(), "source")
            },
            SceneOp::TombstoneSource { index } => tombstone(&mut tables.sources, index.0, "source"),
            SceneOp::AddSpace { index, value } => {
                append(&mut tables.spaces, index.0, value.clone(), "space")
            },
            SceneOp::UpdateSpace { index, value } => {
                update(&mut tables.spaces, index.0, value.clone(), "space")
            },
            SceneOp::TombstoneSpace { index } => tombstone(&mut tables.spaces, index.0, "space"),
            SceneOp::AddBackdrop { index, value } => {
                append(&mut tables.backdrops, index.0, value.clone(), "backdrop")
            },
            SceneOp::UpdateBackdrop { index, value } => {
                update(&mut tables.backdrops, index.0, value.clone(), "backdrop")
            },
            SceneOp::TombstoneBackdrop { index } => {
                tombstone(&mut tables.backdrops, index.0, "backdrop")
            },
            SceneOp::AddItem {
                index,
                value,
                order,
            } => {
                append(&mut tables.items, index.0, value.clone(), "item")?;
                append(&mut tables.item_order, index.0, *order, "item order")
            },
            SceneOp::UpdateItem { index, value } => {
                update(&mut tables.items, index.0, value.clone(), "item")
            },
            SceneOp::TombstoneItem { index } => {
                tombstone(&mut tables.items, index.0, "item")?;
                tombstone(&mut tables.item_order, index.0, "item order")
            },
            SceneOp::SetItemLayer { index, layer } => {
                active_mut(&mut tables.items, index.0, "item")?.layer = *layer;
                Ok(())
            },
            SceneOp::SetItemOrder { index, order } => {
                *active_mut(&mut tables.item_order, index.0, "item order")? = *order;
                Ok(())
            },
            SceneOp::AddRelation { index, value } => {
                append(&mut tables.relations, index.0, value.clone(), "relation")
            },
            SceneOp::UpdateRelation { index, value } => {
                update(&mut tables.relations, index.0, value.clone(), "relation")
            },
            SceneOp::TombstoneRelation { index } => {
                tombstone(&mut tables.relations, index.0, "relation")
            },
            SceneOp::AddRegion { index, value } => {
                append(&mut tables.regions, index.0, value.clone(), "region")
            },
            SceneOp::UpdateRegion { index, value } => {
                update(&mut tables.regions, index.0, value.clone(), "region")
            },
            SceneOp::TombstoneRegion { index } => tombstone(&mut tables.regions, index.0, "region"),
            SceneOp::AddFold { index, value } => {
                append(&mut tables.folds, index.0, value.clone(), "fold")
            },
            SceneOp::UpdateFold { index, value } => {
                update(&mut tables.folds, index.0, value.clone(), "fold")
            },
            SceneOp::SetFoldStandIn { index, stand_in } => {
                active_mut(&mut tables.folds, index.0, "fold")?.stand_in = stand_in.clone();
                Ok(())
            },
            SceneOp::TombstoneFold { index } => tombstone(&mut tables.folds, index.0, "fold"),
            SceneOp::SetRelationConstraints { reports, order } => {
                self.tables.relation_constraints = reports.clone();
                self.tables.arrangement_order = order.clone();
                Ok(())
            },
            SceneOp::SetFrame { frame } => {
                self.tables.frame = frame.clone();
                Ok(())
            },
            SceneOp::SetBounds { bounds } => {
                tables.bounds = *bounds;
                Ok(())
            },
            SceneOp::SetGeneration { generation } => {
                tables.generation = *generation;
                Ok(())
            },
        }
    }
}

fn append<T>(
    slots: &mut Vec<Option<T>>,
    index: u32,
    value: T,
    table: &str,
) -> Result<(), DiffError> {
    if index as usize != slots.len() {
        return operation_error(format!(
            "{table} add index {index} must append at {}; tombstones are not reusable",
            slots.len()
        ));
    }
    slots.push(Some(value));
    Ok(())
}

fn update<T>(slots: &mut [Option<T>], index: u32, value: T, table: &str) -> Result<(), DiffError> {
    *active_mut(slots, index, table)? = value;
    Ok(())
}

fn tombstone<T>(slots: &mut [Option<T>], index: u32, table: &str) -> Result<(), DiffError> {
    let Some(slot) = slots.get_mut(index as usize) else {
        return operation_error(format!("{table} tombstone index {index} is out of range"));
    };
    *slot = None;
    Ok(())
}

fn active_mut<'a, T>(
    slots: &'a mut [Option<T>],
    index: u32,
    table: &str,
) -> Result<&'a mut T, DiffError> {
    slots
        .get_mut(index as usize)
        .and_then(Option::as_mut)
        .ok_or_else(|| {
            DiffError::InvalidOperation(format!("{table} index {index} is absent or tombstoned"))
        })
}

fn operation_error<T>(message: impl Into<String>) -> Result<T, DiffError> {
    Err(DiffError::InvalidOperation(message.into()))
}

#[cfg(test)]
#[path = "diff/tests.rs"]
mod tests;
