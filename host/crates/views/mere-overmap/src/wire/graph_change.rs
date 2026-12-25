//! A graph as the edits since a version the door already holds.

use super::*;
use kernel::graph::AttributedDelta;
use std::collections::BTreeMap;

/// Tells Djinn which head of each session this door has, in place of what it
/// said before. A graph is then offered as `SessionGraphChangeV1` where only
/// plain edits lead from the held head to the current one.
pub const HOLD_INTENT: &str = "mere.session.hold";
pub const HOLD_SCHEMA: &str = "mere.session.hold/v1";
/// On a graph's card: the head its edits start from.
pub const FROM_LABEL: &str = "From";
/// The most sessions a door may say it holds.
pub const HELD: usize = 8;

pub type HeldHeads = BTreeMap<SessionId, String>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HoldV1 {
    pub schema: String,
    pub heads: HeldHeads,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditsAt {
    pub at_ms: u64,
    pub entries: Vec<AttributedDelta>,
}

pub const SESSION_GRAPH_CHANGE_SCHEMA: &str = "mere.session.graph-change/v1";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionGraphChangeV1 {
    pub schema: String,
    pub application: String,
    pub session: SessionId,
    pub read_only: bool,
    pub epoch: SceneEpoch,
    pub revision: Revision,
    pub from: String,
    pub edits: Vec<EditsAt>,
}
