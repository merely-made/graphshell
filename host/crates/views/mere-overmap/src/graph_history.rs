use pandect::SessionId;
use serde::{Deserialize, Serialize};

pub const SHOW_GRAPH_REVISION_INTENT: &str = "mere.graph.show-revision";
pub const FOLLOW_LIVE_INTENT: &str = "mere.graph.follow-live";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphRevisionSelectionV1 {
    pub session: SessionId,
    pub cursor: u64,
    pub digest: Option<String>,
}
