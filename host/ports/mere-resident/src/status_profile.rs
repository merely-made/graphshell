// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The profile mismatch in the status: a resident started locked was
//! unlocked later while the custodian held another profile than `--profile`
//! asked for (custody D21). Identity stays pending; status names both
//! profiles until the profile intent switches it.

use std::sync::Arc;
use std::time::Duration;

use dramatis::view::{ProfileMismatch, VaultLockView};
use dramatis_resident::custody_host::ResidentCustody;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::resident_status::ResidentStatusSource;

/// How often a held mismatch is re-read, to see the switch land.
const RECHECK: Duration = Duration::from_secs(2);

/// The profile the custodian holds and the one this resident was started with.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileMismatchV1 {
    pub held: String,
    pub wanted: String,
    /// What resolves it.
    pub resolve: String,
}

impl From<ProfileMismatch> for ProfileMismatchV1 {
    fn from(found: ProfileMismatch) -> Self {
        Self {
            held: found.held,
            wanted: found.wanted,
            resolve: "switch the profile (the Dramatis pane's \"Speak as this persona\")".into(),
        }
    }
}

/// The mismatch the custodian reports now, if any.
pub fn read_mismatch(host: &dyn ResidentCustody) -> Option<ProfileMismatchV1> {
    host.snapshot().ok().and_then(|s| s.vault.profile_mismatch).map(ProfileMismatchV1::from)
}

/// Set the status's lock and mismatch from `host` and keep them current:
/// the mismatch is read at each lock change and, while one is held, until
/// it clears. Returns the host's lock receiver for the caller's own watch.
/// Must run inside the tokio runtime.
pub fn follow(host: &Arc<dyn ResidentCustody>, status: &ResidentStatusSource) -> watch::Receiver<VaultLockView> {
    let mut lock = host.lock_state();
    let initial = *lock.borrow_and_update();
    status.update(|status| status.lock = initial.into());
    let (host, status, mut changes) = (Arc::clone(host), status.clone(), lock.clone());
    tokio::spawn(async move {
        loop {
            let reader = Arc::clone(&host);
            let found = tokio::task::spawn_blocking(move || read_mismatch(reader.as_ref())).await.unwrap_or(None);
            let held = found.is_some();
            status.update(|status| status.profile_mismatch = found);
            let next = if held {
                tokio::select! { next = changes.changed() => Some(next), () = tokio::time::sleep(RECHECK) => None }
            } else {
                Some(changes.changed().await)
            };
            if matches!(next, Some(Err(_))) {
                return;
            }
        }
    });
    lock
}
