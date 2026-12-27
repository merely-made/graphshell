use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const STATUS_SCHEMA: &str = "djinn.resident-status/v2";
pub const EVENTS_SCHEMA: &str = "djinn.resident-events/v1";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResidentStatus {
    pub schema: String,
    pub pid: u32,
    pub started_ms: u64,
    pub installed: bool,
    pub ready: bool,
    pub startup_unlock: String,
    pub protection: String,
    pub lock: String,
    pub endpoints: StatusEndpoints,
    pub sync: Option<StatusSync>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusEndpoints {
    pub browser: String,
    pub app: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusSync {
    pub node_id: String,
    pub ticket: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResidentEvent {
    pub schema: String,
    pub at_ms: u64,
    pub pid: u32,
    pub event: String,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(flatten)]
    pub other: Map<String, Value>,
}

pub fn parse_events(text: &str) -> Vec<ResidentEvent> {
    text.lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}
