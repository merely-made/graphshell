use incipit::view::AttentionState;
use serde::{Deserialize, Serialize};

pub const SET_ATTENTION_INTENT: &str = "mere.session.attention";
pub const SET_ATTENTION_SCHEMA: &str = "mere.session.attention/v1";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetAttentionV1 {
    pub schema: String,
    pub view: String,
    pub state: AttentionState,
}

impl SetAttentionV1 {
    pub fn new(view: impl Into<String>, state: AttentionState) -> Self {
        Self {
            schema: SET_ATTENTION_SCHEMA.to_string(),
            view: view.into(),
            state,
        }
    }
}
