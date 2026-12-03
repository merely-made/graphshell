// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The graph history controls on an admitted mere route.

use pandect::SessionId;
use serde::{Deserialize, Serialize};

/// Select a graph journal cursor in the requesting connection.
pub const SHOW_GRAPH_REVISION_INTENT: &str = "mere.graph.show-revision";
/// Return that connection to the graph it follows live.
pub const FOLLOW_LIVE_INTENT: &str = "mere.graph.follow-live";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphRevisionSelectionV1 {
    pub session: SessionId,
    pub cursor: u64,
    /// Required when reopening a saved selection, to verify the journal prefix.
    pub digest: Option<String>,
}
