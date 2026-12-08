// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! `djinn --lock`: the control route's lock intent, the way `--unlock`
//! unlocks. The resident's host takes the lock (custody's lock operation).

use std::sync::Arc;

use graphshell_door::projection::AppBrokerClient;
use ostiary::app_client::AppClientError;

use crate::resident_status::control_intent;

/// Lock the vault; the payload is empty.
pub const LOCK_INTENT: &str = "djinn.resident/lock-v1";

/// Locks the vault; the reason on refusal.
pub type Locker = Arc<dyn Fn() -> Result<(), String> + Send + Sync>;

/// What `djinn --lock` sends through an open `resident-control-v1` route.
pub async fn request_lock(client: &mut AppBrokerClient) -> Result<(), AppClientError> {
    control_intent(client, LOCK_INTENT, Vec::new(), "lock").await
}
