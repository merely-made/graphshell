// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0
//! Read the persisted co-op grant without attaching to the graph or advancing its epoch.

use super::*;

/// The identity and operations granted for this graph. Invitation material stays with the owner.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GraphGuestAccess {
    pub identity: [u8; 32],
    pub can_edit: bool,
}

pub(super) async fn read_saved<B: muniment::Backend>(
    slots: &JsonSlots<B>,
    graph: SessionId,
    owner: [u8; 32],
) -> Result<Option<Saved>, String> {
    let Some(mut value) = slots
        .load::<serde_json::Value>(&slot(graph))
        .await
        .map_err(|e| e.to_string())?
    else {
        return Ok(None);
    };
    // A version 1 invitation is refused (persona document D94): it and its
    // revocation are dropped, and the owner is told to invite again.
    let version = value.pointer("/invitation/version").and_then(serde_json::Value::as_u64);
    let refused = version.is_some_and(|v| v != u64::from(crate::invitation::VERSION));
    if refused {
        value["invitation"] = serde_json::Value::Null;
        value["revocation"] = serde_json::Value::Null;
    }
    let mut saved: Saved = serde_json::from_value(value).map_err(|e| e.to_string())?;
    saved.refused = refused;
    if saved.version != 1 || saved.owner != owner || saved.graph != graph {
        return Err("co-op owner or graph does not match this store".into());
    }
    if let Some(invite) = &saved.invitation {
        invite.check(&TERMS)?;
        if invite.owner.root() != owner || invite.session != *graph.as_uuid() {
            return Err("stored invitation belongs to another graph".into());
        }
    }
    if let Some(r) = &saved.revocation {
        let invitation = saved
            .invitation
            .as_ref()
            .ok_or("revocation without invitation")?;
        if r.revocation.issuer != owner
            || r.revocation.certificate != invitation.grant.certificate.id()
        {
            return Err("stored revocation names another invitation".into());
        }
        r.check()
            .map_err(|e| format!("invalid stored revocation: {e:?}"))?;
    }
    Ok(Some(saved))
}

/// Read only the current graph invitation. The caller verifies persona and custody.
/// Absence covers an unshared graph, an expired invitation, and a revoked invitation.
pub async fn read_guest_access<B: muniment::Backend>(
    backend: B,
    graph: SessionId,
    owner: [u8; 32],
    now: u64,
) -> Result<Option<GraphGuestAccess>, String> {
    let Some(saved) = read_saved(&JsonSlots::new(backend), graph, owner).await? else {
        return Ok(None);
    };
    let Some(invite) = saved.invitation else {
        return Ok(None);
    };
    let Ok(identity) =
        invite.guest_access(invite.guest.peer(), false, saved.revocation.is_some(), now)
    else {
        return Ok(None);
    };
    Ok(Some(GraphGuestAccess {
        identity,
        can_edit: invite.write,
    }))
}
