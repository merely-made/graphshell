// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! What every arm's health check reads from the resident: its
//! `--resident-status` and `--version` fields, and whether its agent replied.

use serde::Deserialize;

/// The status fields the health check reads.
#[derive(Deserialize)]
pub struct Status {
    pub pid: u32,
    pub ready: bool,
    #[serde(default)]
    pub lock: Option<String>,
    #[serde(default)]
    pub build: Option<Build>,
    pub endpoints: Endpoints,
}

#[derive(Deserialize)]
pub struct Build {
    pub version: String,
}

#[derive(Deserialize)]
pub struct Endpoints {
    pub agent: String,
}

/// Whether `ssh-add -l` reached an agent (D48): 0 lists keys, and 1 is any
/// reply the agent gave, an empty list or a refusal (a locked vault's
/// agent refuses); 2 and anything else mean no agent answered.
pub fn agent_answered(code: Option<i32>) -> bool {
    matches!(code, Some(0 | 1))
}
