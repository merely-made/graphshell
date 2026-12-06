// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! `djinn --unlock` with no resident answering: find or start the custodian
//! and send it `Operation::Unlock` directly (custody D20). The unlocker and
//! the resident are one principal, so the unlock counts as consent for
//! Djinn's per-generation grants, and the resident follows the lock fact.

use std::path::Path;
use std::time::Duration;

use custody_wire::contract::{Operation, Outcome};
use custody_wire::{Client, Secret};
use dramatis_resident::custodian::InstalledCustodian;

const UNLOCK_DEADLINE: Duration = Duration::from_secs(60);

/// A session with the installed custodian, after the client checks its OS
/// identity.
pub fn open_client(installed: &InstalledCustodian) -> Result<Client, String> {
    #[cfg(unix)]
    let connector = custody_wire::transport::UnixSocketConnector::new(&installed.endpoint).with_signed(installed.server.signed.clone());
    #[cfg(windows)]
    let connector = custody_wire::transport::NamedPipeConnector::new(&installed.endpoint);
    Client::open(&connector, &installed.server).map_err(|e| e.to_string())
}

/// Unlock the custodian with `passphrase`, then write the certificate file
/// as settings say. The text says what happened.
pub fn unlock_direct(passphrase: &[u8], settings: &Path) -> Result<String, String> {
    let session_note = crate::custodian_launch::ensure_started()?;
    let installed = InstalledCustodian::load()?
        .ok_or_else(|| format!("no custodian is set up (expected {}); run `djinn-custodian setup`", dramatis_resident::custodian::installed_path().display()))?;
    let client = open_client(&installed)?;
    let note = match client.call(Operation::Unlock { passphrase: Secret::copy_from(passphrase) }, UNLOCK_DEADLINE) {
        Outcome::Success { .. } => "unlocked the custodian",
        Outcome::Refused { code } if code.ends_with("already-unlocked") => "the custodian was already unlocked",
        other => return Err(format!("the custodian did not unlock ({})", other.code().unwrap_or("no reason given"))),
    };
    let ends = session_note.map(|n| format!("; {n}")).unwrap_or_default();
    Ok(format!("{note}; {}{ends}", crate::ssh_certificate::issue_text(&client, settings)))
}
