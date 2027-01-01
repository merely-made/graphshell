//! Serde remote mirrors for bounded reservation of Scenotime arrays.
use sceno::{
    Backdrop, Fold, HeldPlacement, HonoredHold, InstanceId, ProjectedItem, Rect, Region,
    RoutedRelation, SourceRef, Space,
};
use serde::Deserialize;

use scenotime::{EngineRevision, Revision, SceneEpoch};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(remote = "scenotime::SceneTables")]
pub struct Tables {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<sceno::SceneFrame>,
    #[serde(deserialize_with = "crate::budget::table")]
    pub sources: Vec<Option<SourceRef>>,
    #[serde(deserialize_with = "crate::budget::table")]
    pub spaces: Vec<Option<Space>>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::budget::table")]
    pub backdrops: Vec<Option<Backdrop>>,
    #[serde(deserialize_with = "crate::budget::table")]
    pub items: Vec<Option<ProjectedItem>>,
    #[serde(deserialize_with = "crate::budget::table")]
    pub item_order: Vec<Option<i32>>,
    #[serde(deserialize_with = "crate::budget::table")]
    pub relations: Vec<Option<RoutedRelation>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[serde(deserialize_with = "crate::budget::table")]
    pub relation_constraints: Vec<sceno::RelationConstraintReport>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[serde(deserialize_with = "crate::budget::table")]
    pub arrangement_order: Vec<InstanceId>,
    #[serde(deserialize_with = "crate::budget::table")]
    pub regions: Vec<Option<Region>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[serde(deserialize_with = "crate::budget::table")]
    pub folds: Vec<Option<Fold>>,
    pub bounds: Rect,
    pub generation: u64,
    #[serde(default)]
    #[serde(deserialize_with = "crate::budget::table")]
    pub unmet_holds: Vec<HeldPlacement>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::budget::table")]
    pub honored_holds: Vec<HonoredHold>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(remote = "scenotime::SceneSnapshot")]
pub struct Snapshot {
    pub epoch: SceneEpoch,
    pub revision: Revision,
    #[serde(deserialize_with = "Tables::deserialize")]
    pub tables: scenotime::SceneTables,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine_revision: Option<EngineRevision>,
}
