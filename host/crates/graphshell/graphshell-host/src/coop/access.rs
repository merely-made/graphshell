use super::*;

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
        if r.revocation.issuer != invitation.issuer()
            || r.revocation.certificate != invitation.grant.certificate.id()
        {
            return Err("stored revocation names another invitation".into());
        }
        r.check()
            .map_err(|e| format!("invalid stored revocation: {e:?}"))?;
    }
    Ok(Some(saved))
}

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
