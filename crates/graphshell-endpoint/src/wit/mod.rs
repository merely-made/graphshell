// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The projection session over `mere:script`'s WIT interface (capability
//! door C0, D13-D19). This is what an N1 channel carries for every provider,
//! native or component.
//!
//! [`bindings`] is script-witgen's output for the interface. [`WitCarrier`]
//! is a chirograph `Carrier` over any [`SessionCalls`]: the generated client
//! natively ([`Calls`]), or a component's imports. [`WitServer`] serves a
//! complete endpoint through the generated handler, rechecking the session's
//! authority on every call through its [`SessionGate`]; [`serve`] runs it on
//! one channel and closes every session that channel opened when it ends.

#[allow(clippy::all, dead_code, unused, missing_docs)]
pub mod bindings {
    use script_wire::*;
    include!(concat!(env!("OUT_DIR"), "/projection_session.rs"));
}

mod carrier;
mod client;
pub mod payload;
mod server;
#[cfg(feature = "wit-testkit")]
pub mod testkit;

pub use bindings::{Failure, Notice};
pub use carrier::{Fault, SessionCalls, WitCarrier};
pub use client::Calls;
pub use server::{SessionGate, WitServer, serve};

use chirograph::{
    ContentHash, EngineRevision, ProjectionSession, ProtocolVersion, QueryRequest, ResumeRequest,
    RetainedPagesLimits, RetainedPagesRequest, Revision, SceneEpoch,
};
use sceno::{InstanceId, Score};
use serde::{Deserialize, Serialize};

/// The largest frame a channel carries: one capped payload and its call.
pub const MAX_FRAME: usize = payload::MAX_PAYLOAD + 4096;

/// A snapshot request without its session, which the resource holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectionAsk {
    pub version: ProtocolVersion,
    pub score: Score,
}

/// An intent without its session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct IntentCall {
    pub target: InstanceId,
    pub observed_epoch: SceneEpoch,
    pub observed_revision: Revision,
    pub intent: String,
    pub payload: Vec<u8>,
}

/// A resume request without its session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResumeAsk {
    pub epoch: SceneEpoch,
    pub revision: Revision,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine_revision: Option<EngineRevision>,
}

impl ResumeAsk {
    pub fn of(request: ResumeRequest) -> Self {
        Self {
            epoch: request.epoch,
            revision: request.revision,
            engine_revision: request.engine_revision,
        }
    }

    pub fn on(self, session: ProjectionSession) -> ResumeRequest {
        ResumeRequest {
            session,
            epoch: self.epoch,
            revision: self.revision,
            engine_revision: self.engine_revision,
        }
    }
}

/// A query page request without its session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QueryAsk {
    pub query: String,
    pub offset: u64,
    pub result: Option<ContentHash>,
    pub max_bytes: u32,
}

impl QueryAsk {
    pub fn of(request: QueryRequest) -> Self {
        Self {
            query: request.query,
            offset: request.offset,
            result: request.result,
            max_bytes: request.max_bytes,
        }
    }

    pub fn on(self, session: ProjectionSession) -> QueryRequest {
        QueryRequest {
            session,
            query: self.query,
            offset: self.offset,
            result: self.result,
            max_bytes: self.max_bytes,
        }
    }
}

/// A retained-pages read without its session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RetainedPagesAsk {
    pub limits: RetainedPagesLimits,
}

impl RetainedPagesAsk {
    pub fn of(request: RetainedPagesRequest) -> Self {
        Self {
            limits: request.limits,
        }
    }

    pub fn on(self, session: ProjectionSession) -> RetainedPagesRequest {
        RetainedPagesRequest {
            session,
            limits: self.limits,
        }
    }
}
