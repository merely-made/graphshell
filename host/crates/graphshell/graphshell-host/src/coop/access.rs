use super::*;
use parts::Permissions;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GraphGuestAccess {
    pub identity: [u8; 32],
    pub can_edit: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Grant {
    pub invitation: Invitation,
    pub revocation: Option<SignedDelegationRevocation>,
    pub permissions: Permissions,
}

impl Grant {
    pub fn active(&self, now: u64) -> bool {
        self.invitation
            .guest_access(
                self.invitation.guest.peer(),
                false,
                self.revocation.is_some(),
                now,
            )
            .is_ok()
    }
    pub fn status(&self, now: u64) -> &'static str {
        if self.revocation.is_some() {
            "revoked"
        } else if !self.active(now) {
            "expired"
        } else if self.invitation.write {
            "editor"
        } else {
            "reader"
        }
    }
    fn check(&self, owner: [u8; 32], graph: SessionId) -> Result<(), String> {
        let invite = &self.invitation;
        invite.check(&TERMS)?;
        if invite.owner.root() != owner
            || invite.guest.root() == owner
            || invite.session != *graph.as_uuid()
        {
            return Err("stored invitation belongs to another graph".into());
        }
        self.permissions.check(invite.write)?;
        if let Some(r) = &self.revocation {
            if r.revocation.issuer != invite.issuer()
                || r.revocation.certificate != invite.grant.certificate.id()
            {
                return Err("stored revocation names another invitation".into());
            }
            r.check()
                .map_err(|e| format!("invalid stored revocation: {e:?}"))?;
        }
        Ok(())
    }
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
    let version = value
        .pointer("/invitation/version")
        .and_then(serde_json::Value::as_u64);
    let refused = version.is_some_and(|v| v != u64::from(crate::invitation::VERSION));
    if refused {
        value["invitation"] = serde_json::Value::Null;
        value["revocation"] = serde_json::Value::Null;
    }
    let mut saved: Saved = serde_json::from_value(value).map_err(|e| e.to_string())?;
    saved.refused = refused;
    if !matches!(saved.version, 1 | 2) || saved.owner != owner || saved.graph != graph {
        return Err("co-op owner or graph does not match this store".into());
    }

    if saved.version == 1 && saved.members.is_empty() {
        if let Some(invitation) = saved.invitation.take() {
            saved.members.push(Grant {
                permissions: Permissions::default(),
                invitation,
                revocation: saved.revocation.take(),
            });
        }
        saved.version = 2;
    }
    if saved.version != 2 || saved.invitation.is_some() || saved.revocation.is_some() {
        return Err("inconsistent co-op membership".into());
    }
    let mut people = std::collections::BTreeSet::new();
    let mut peers = std::collections::BTreeSet::new();
    for grant in &saved.members {
        grant.check(owner, graph)?;
        if !people.insert(grant.invitation.guest.root())
            || !peers.insert(grant.invitation.guest.peer())
        {
            return Err("ambiguous stored membership".into());
        }
    }
    saved.collection.validate()?;
    Ok(Some(saved))
}

pub async fn read_guest_list<B: muniment::Backend>(
    backend: B,
    graph: SessionId,
    owner: [u8; 32],
    now: u64,
) -> Result<Vec<GraphGuestAccess>, String> {
    let Some(saved) = read_saved(&JsonSlots::new(backend), graph, owner).await? else {
        return Ok(Vec::new());
    };
    Ok(saved
        .members
        .iter()
        .filter(|m| m.active(now))
        .map(|g| GraphGuestAccess {
            identity: g.invitation.guest.root(),
            can_edit: g.invitation.write,
        })
        .collect())
}

pub async fn read_guest_access<B: muniment::Backend>(
    backend: B,
    graph: SessionId,
    owner: [u8; 32],
    now: u64,
) -> Result<Option<GraphGuestAccess>, String> {
    Ok(read_guest_list(backend, graph, owner, now).await?.pop())
}

impl<B: pandect::graph_session::LegacyTransactionBackend + Clone> Owner<B> {
    pub async fn invite(
        &mut self,
        signer: &dyn Signer,
        guest: Contact,
        write: bool,
        expires: u64,
    ) -> Result<Invitation, String> {
        guest.check(&TERMS)?;
        if signer.master_public_key().to_bytes() != self.saved.owner
            || guest.root() == self.saved.owner
        {
            return Err("invite requires the owner and a distinct guest".into());
        }
        let now = now_ms();
        if let Some(current) = self.saved.members.iter().find(|g| {
            g.invitation.guest.root() == guest.root() || g.invitation.guest.peer() == guest.peer()
        }) {
            if current.active(now) {
                if current.invitation.guest == guest && current.invitation.write == write {
                    return Ok(current.invitation.clone());
                }
                return Err("end this guest's access before changing their invitation".into());
            }
            if current.invitation.guest.root() != guest.root() {
                return Err("a peer cannot represent two participants".into());
            }
        }
        let invitation = Invitation::issue(
            signer,
            &TERMS,
            *self.graph_id().as_uuid(),
            guest,
            write,
            now,
            expires,
        )?;
        let mut saved = self.saved.clone();
        saved
            .members
            .retain(|g| g.invitation.guest.root() != invitation.guest.root());
        saved.members.push(Grant {
            invitation: invitation.clone(),
            revocation: None,
            permissions: Permissions::default(),
        });
        self.save(saved).await?;
        Ok(invitation)
    }
    pub async fn revoke(&mut self, signer: &dyn Signer) -> Result<(), String> {
        self.revoke_only(signer).await.map(|_| ())
    }

    /// The last invitation can be inactive. Return the actual revocation for
    /// the transport ledger instead of looking it up by invitation order.
    pub async fn revoke_only(
        &mut self,
        signer: &dyn Signer,
    ) -> Result<SignedDelegationRevocation, String> {
        let mut active = self.saved.members.iter().filter(|g| g.active(now_ms()));
        let person = active
            .next()
            .ok_or("no guest invitation")?
            .invitation
            .guest
            .root();
        if active.next().is_some() {
            return Err("choose the guest whose access should end".into());
        }
        self.revoke_guest(signer, person).await
    }

    pub async fn revoke_guest(
        &mut self,
        signer: &dyn Signer,
        person: [u8; 32],
    ) -> Result<SignedDelegationRevocation, String> {
        let mut saved = self.saved.clone();
        let grant = saved
            .members
            .iter_mut()
            .find(|g| g.invitation.guest.root() == person)
            .ok_or("no guest invitation")?;
        let revocation = grant.invitation.revoke(signer, now_ms())?;
        grant.revocation = Some(revocation.clone());
        self.save(saved).await?;
        self.active.disconnect(person, None);
        Ok(revocation)
    }

    pub async fn set_permissions(
        &mut self,
        signer: &dyn Signer,
        person: [u8; 32],
        permissions: Permissions,
    ) -> Result<(), String> {
        if signer.master_public_key().to_bytes() != self.saved.owner {
            return Err("owner required".into());
        }
        if let Some((_, member)) = self.active.tabs.get_mut(&person) {
            if member.expires <= now_ms() {
                return Err("Browser invitation ended".into());
            }
            permissions.check(member.editor)?;
            member.permissions = permissions;
            if !permissions.point {
                self.active.clear_point(person)
            }
            return Ok(());
        }
        let mut saved = self.saved.clone();
        let grant = saved
            .members
            .iter_mut()
            .find(|g| g.active(now_ms()) && g.invitation.guest.root() == person)
            .ok_or("no active guest invitation")?;
        permissions.check(grant.invitation.write)?;
        grant.permissions = permissions;
        self.save(saved).await?;
        if !permissions.point {
            self.active.clear_point(person)
        }
        Ok(())
    }

    pub(super) fn member(&self, peer: [u8; 32]) -> Result<&Grant, String> {
        if self.access_guard.as_ref().is_some_and(|guard| !guard()) {
            return Err("owner authority unavailable".into());
        }
        self.saved
            .members
            .iter()
            .find(|g| g.invitation.guest.peer() == peer)
            .ok_or_else(|| "no guest invitation".into())
    }

    pub(super) fn guest(&self, peer: [u8; 32], write: bool) -> Result<[u8; 32], String> {
        let grant = self.member(peer)?;
        grant
            .invitation
            .guest_access(peer, write, grant.revocation.is_some(), now_ms())
    }
    pub fn admits(
        &self,
        principal: &notochord::AdmittedPrincipal,
        chain: &[SignedDelegationCertificate],
    ) -> Result<(), String> {
        let grant = self.member(principal.subject)?;
        if grant.invitation.session != *self.graph_id().as_uuid() {
            return Err("invitation does not authorize this graph route".into());
        }
        grant.invitation.admits(
            &TERMS,
            principal,
            chain,
            grant.revocation.is_some(),
            now_ms(),
        )
    }
}
