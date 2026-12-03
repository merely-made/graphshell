// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! What every arm's health check reads from the resident: its
//! `--resident-status` and `--version` fields, its services, and whether its
//! agent replied.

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
    #[serde(default)]
    pub services: Option<Services>,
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

/// What the resident was configured to offer and which of it opened, as
/// `mere-resident`'s `ServicesV1` writes it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Services {
    pub reservoir: String,
    pub meres: Meres,
    pub routes: Vec<Service>,
    pub applications: Vec<Service>,
}

/// How many meres, without their names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct Meres {
    pub configured: u64,
    pub opened: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Service {
    pub name: String,
    pub opened: bool,
}

impl Services {
    /// What was open here and is not in `now`, one phrase each.
    pub fn lost(&self, now: &Self) -> Vec<String> {
        let mut lost = Vec::new();
        if self.reservoir == "open" && now.reservoir != "open" {
            lost.push(format!("the reservoir ({})", now.reservoir));
        }
        if now.meres.opened < self.meres.opened {
            lost.push(format!(
                "meres ({} open, {} before)",
                now.meres.opened, self.meres.opened
            ));
        }
        for (kind, before, after) in [
            ("route", &self.routes, &now.routes),
            ("application", &self.applications, &now.applications),
        ] {
            for service in before.iter().filter(|service| service.opened) {
                let reason = match after.iter().find(|other| other.name == service.name) {
                    Some(other) if other.opened => continue,
                    Some(_) => "did not open",
                    None => "not configured",
                };
                lost.push(format!("{kind} {} ({reason})", service.name));
            }
        }
        lost
    }
}

/// Whether `ssh-add -l` reached an agent (D48): 0 lists keys, and 1 is any
/// reply the agent gave, an empty list or a refusal (a locked vault's
/// agent refuses); 2 and anything else mean no agent answered.
pub fn agent_answered(code: Option<i32>) -> bool {
    matches!(code, Some(0 | 1))
}
