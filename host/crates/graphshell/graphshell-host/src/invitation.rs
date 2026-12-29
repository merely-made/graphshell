mod contact;
#[cfg(any(test, feature = "test-signer"))]
mod test_party;

pub use contact::{
    Contact, INVITE_AGAIN, InvitationParty, VERSION, signing_label, this_device,
};

use crate::admission::open_session_for;
use chirograph::ContentHash;
use crate::network_carrier::projection_binding;
use insigne::{
    delegation::{
        CapabilityScope, DelegationCertificate, DelegationParent, DelegationRevocation,
        SignedDelegationCertificate, SignedDelegationRevocation,
    },
};
use notochord::{
    AdmittedPrincipal, NetworkId, ProfileRef, RequestedAction, SessionHello, TrafficClass,
};
use personae::IdentityProvider;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const QUERY_ACTION: &str = "query";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvitationTerms {
    pub domain: &'static str,
    pub label: &'static str,
    pub network_label: &'static [u8],
    pub path_root: &'static str,
}

impl InvitationTerms {
    pub fn path(&self, session: Uuid) -> String {
        format!("{}/{}", self.path_root, session)
    }
    pub fn network(&self, owner: [u8; 32], session: Uuid) -> [u8; 32] {
        *blake3::hash(&[self.network_label, &owner, session.as_bytes()].concat()).as_bytes()
    }
    pub fn query_path(&self, session: Uuid, query: &ContentHash) -> String {
        format!("{}/query/{query}", self.path(session))
    }
    pub fn granted_query(&self, action: &RequestedAction) -> Option<(Uuid, ContentHash)> {
        if action.domain != self.domain || action.action != QUERY_ACTION {
            return None;
        }
        let rest = action.path.strip_prefix(self.path_root)?.strip_prefix('/')?;
        let (session, digest) = rest.split_once("/query/")?;
        let granted = (Uuid::parse_str(session).ok()?, ContentHash::from_hex(digest).ok()?);
        (self.query_path(granted.0, &granted.1) == action.path).then_some(granted)
    }
    pub fn scope(&self, owner: [u8; 32], session: Uuid) -> CapabilityScope {
        CapabilityScope {
            domain: self.domain.into(),
            resource: self.network(owner, session).to_vec(),
            path_prefix: self.path(session),
            actions: ["connect".into()].into_iter().collect(),
        }
    }
    fn invitation_scope(
        &self,
        owner: [u8; 32],
        session: Uuid,
        write: bool,
        query: Option<&ContentHash>,
    ) -> CapabilityScope {
        let mut value = self.scope(owner, session);
        if let Some(query) = query {
            value.path_prefix = self.query_path(session, query);
            value.actions = [QUERY_ACTION.into()].into_iter().collect();
            return value;
        }
        if write {
            value.actions.insert("edit".into());
        }
        value
    }
}

pub trait Signer: IdentityProvider + InvitationParty {
    /// The key that signs a new invitation under `label`: the main key, or this machine's own
    /// where custody holds no main key. `certificate` and `revocation` sign as the issuer they name.
    fn issuer(&self, label: &str) -> Result<[u8; 32], String> {
        let _ = label;
        Ok(self.master_public_key().to_bytes())
    }
    fn certificate(
        &self,
        value: DelegationCertificate,
    ) -> Result<SignedDelegationCertificate, String>;
    fn revocation(&self, value: DelegationRevocation)
    -> Result<SignedDelegationRevocation, String>;
}

#[cfg(any(test, feature = "test-signer"))]
impl Signer for personae::InMemoryProvider {
    fn certificate(
        &self,
        value: DelegationCertificate,
    ) -> Result<SignedDelegationCertificate, String> {
        use personae::delegation::Issue;
        SignedDelegationCertificate::issue(self, value).map_err(|e| e.to_string())
    }
    fn revocation(
        &self,
        value: DelegationRevocation,
    ) -> Result<SignedDelegationRevocation, String> {
        use personae::delegation::Issue;
        SignedDelegationRevocation::issue(self, value).map_err(|e| e.to_string())
    }
}

#[cfg(feature = "custody-client")]
impl Signer for castellan_client::custody_identity::CustodyIdentity {
    fn certificate(
        &self,
        value: DelegationCertificate,
    ) -> Result<SignedDelegationCertificate, String> {
        self.issue_certificate(value).map_err(|e| e.to_string())
    }
    fn revocation(
        &self,
        value: DelegationRevocation,
    ) -> Result<SignedDelegationRevocation, String> {
        self.issue_revocation(value).map_err(|e| e.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Invitation {
    pub version: u16,
    #[serde(rename = "graph")]
    pub session: Uuid,
    pub owner: Contact,
    pub guest: Contact,
    pub write: bool,
    pub grant: SignedDelegationCertificate,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<ContentHash>,
}

impl Invitation {
    pub fn issue(
        signer: &dyn Signer,
        terms: &InvitationTerms,
        session: Uuid,
        guest: Contact,
        write: bool,
        now: u64,
        expires: u64,
    ) -> Result<Self, String> {
        Self::issue_grant(signer, terms, session, guest, write, None, now, expires)
    }

    pub fn issue_query(
        signer: &dyn Signer,
        terms: &InvitationTerms,
        session: Uuid,
        guest: Contact,
        query: ContentHash,
        now: u64,
        expires: u64,
    ) -> Result<Self, String> {
        Self::issue_grant(signer, terms, session, guest, false, Some(query), now, expires)
    }

    #[allow(clippy::too_many_arguments)]
    fn issue_grant(
        signer: &dyn Signer,
        terms: &InvitationTerms,
        session: Uuid,
        guest: Contact,
        write: bool,
        query: Option<ContentHash>,
        now: u64,
        expires: u64,
    ) -> Result<Self, String> {
        guest.check(terms)?;
        let owner = signer.master_public_key().to_bytes();
        if guest.root() == owner {
            return Err("invite requires the owner and a distinct guest".into());
        }
        if expires <= now || expires - now > 30 * 24 * 60 * 60 * 1000 {
            return Err("choose an expiry within thirty days".into());
        }
        let mut nonce = [0; 32];
        getrandom::fill(&mut nonce).expect("operating system random source");
        let grant = signer.certificate(DelegationCertificate::new(
            DelegationParent::Root(owner),
            signer.issuer(terms.label)?,
            guest.peer(),
            terms.invitation_scope(owner, session, write, query.as_ref()),
            now.saturating_sub(30_000),
            now.saturating_sub(30_000),
            Some(expires),
            0,
            nonce,
        ))?;
        let owner_contact = Contact::create(signer, terms)?;
        if owner_contact.root() != owner {
            return Err("the owner's documents name another persona".into());
        }
        let invitation = Self {
            version: VERSION,
            session,
            owner: owner_contact,
            guest,
            write,
            grant,
            query,
        };
        invitation.check(terms)?;
        Ok(invitation)
    }

    pub fn check(&self, terms: &InvitationTerms) -> Result<(), String> {
        self.owner.check(terms)?;
        self.guest.check(terms)?;
        let c = &self.grant.certificate;
        self.grant
            .check()
            .map_err(|e| format!("invalid invitation signature: {e:?}"))?;
        if self.version != VERSION {
            return Err(INVITE_AGAIN.into());
        }
        let signs = c.issuer == self.owner.root() || self.owner.signing_key() == Some(c.issuer);
        if !signs
            || c.subject != self.guest.peer()
            || c.parent != DelegationParent::Root(self.owner.root())
            || c.scope
                != terms.invitation_scope(self.owner.root(), self.session, self.write, self.query.as_ref())
            || c.remaining_delegation_depth != 0
            || (self.write && self.query.is_some())
        {
            return Err("invitation does not bind this owner, graph and guest".into());
        }
        Ok(())
    }

    /// The owner's main key, or the listed machine of theirs that signed this.
    pub fn issuer(&self) -> [u8; 32] {
        self.grant.certificate.issuer
    }

    /// Refuses an invitation from or to a machine that a newer list in `lists` leaves out.
    pub fn heard<'a>(&self, lists: impl IntoIterator<Item = &'a String>) -> Result<(), String> {
        let lists: Vec<_> = lists.into_iter().map(String::as_str).collect();
        self.owner.heard_all(lists.iter().copied())?;
        self.guest.heard_all(lists)
    }

    pub fn action(&self, terms: &InvitationTerms) -> RequestedAction {
        match &self.query {
            Some(query) => RequestedAction {
                domain: terms.domain.into(),
                path: terms.query_path(self.session, query),
                action: QUERY_ACTION.into(),
            },
            None => RequestedAction {
                domain: terms.domain.into(),
                path: terms.path(self.session),
                action: "connect".into(),
            },
        }
    }

    pub fn guest_access(&self, peer: [u8; 32], write: bool, revoked: bool, now: u64)
    -> Result<[u8; 32], String> {
        if self.guest.peer() != peer {
            return Err("this guest is not invited".into());
        }
        if revoked {
            return Err("guest access was revoked".into());
        }
        if self.grant.certificate.expires_at_ms.is_none_or(|end| now > end) {
            return Err("guest access expired".into());
        }
        if write && !self.write {
            return Err("guest has read-only access".into());
        }
        Ok(self.guest.root())
    }

    pub fn admits(
        &self,
        terms: &InvitationTerms,
        principal: &AdmittedPrincipal,
        chain: &[SignedDelegationCertificate],
        revoked: bool,
        now: u64,
    ) -> Result<(), String> {
        self.guest_access(principal.subject, false, revoked, now)?;
        if principal.action != self.action(terms)
            || chain.len() != 1
            || chain[0] != self.grant
        {
            return Err("invitation does not authorize this graph route".into());
        }
        Ok(())
    }

    pub fn revoke(&self, signer: &dyn Signer, now: u64) -> Result<SignedDelegationRevocation, String> {
        if signer.master_public_key().to_bytes() != self.owner.root() {
            return Err("only the owner can end guest access".into());
        }
        let mut nonce = [0; 32];
        getrandom::fill(&mut nonce).expect("operating system random source");
        signer.revocation(DelegationRevocation::new(
            self.grant.certificate.id(),
            self.issuer(),
            self.grant.certificate.scope.clone(),
            now,
            nonce,
        ))
    }

    pub fn hello(
        &self,
        terms: &InvitationTerms,
        party: &dyn InvitationParty,
        profile: ProfileRef,
        local_peer: transport::PeerID,
    ) -> Result<SessionHello, String> {
        self.hello_bound(terms, party, profile, &projection_binding(local_peer))
    }

    pub fn hello_bound(
        &self,
        terms: &InvitationTerms,
        party: &dyn InvitationParty,
        profile: ProfileRef,
        binding: &notochord::ProofBinding,
    ) -> Result<SessionHello, String> {
        // A machine that its own custody no longer lists gets no contact, so it stops here.
        let own = Contact::create(party, terms)?;
        let key = party.carrier(terms.label)?;
        if own.peer() != self.guest.peer() || key.public_key().to_bytes() != self.guest.peer() {
            return Err("contact or invitation belongs to another graph or person".into());
        }
        let signing = personae::InMemoryProvider::from_seed(key.to_seed());
        let mut nonce = [0; 32];
        getrandom::fill(&mut nonce).expect("operating system random source");
        open_session_for(
            &signing,
            NetworkId(terms.network(self.owner.root(), self.session)),
            profile,
            self.action(terms),
            TrafficClass::Interactive,
            nonce,
            binding,
            vec![self.grant.clone()],
        )
        .map_err(|e| e.to_string())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
    pub version: u16,
    #[serde(rename = "graph")]
    pub session: Uuid,
    pub owner: Contact,
    pub ticket: String,
}

impl Card {
    pub fn check(&self, terms: &InvitationTerms, invitation: &Invitation) -> Result<(), String> {
        invitation.check(terms)?;
        self.owner.check(terms)?;
        invitation.owner.heard(self.owner.documents().0)?;
        self.owner.heard(invitation.owner.documents().0)?;
        if self.version != VERSION {
            return Err(INVITE_AGAIN.into());
        }
        if self.session != invitation.session || !self.owner.same_party(&invitation.owner) {
            return Err("contact or invitation belongs to another graph or person".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use personae::InMemoryProvider;

    const TERMS: InvitationTerms = InvitationTerms {
        domain: "test.invitation",
        label: "test-invitation",
        network_label: b"test.invitation/v1",
        path_root: "/services/projection/test",
    };

    #[test]
    fn an_issued_invitation_checks_keeps_its_saved_field_and_refuses_another_label() {
        let owner = InMemoryProvider::from_seed([1; 32]);
        let guest = InMemoryProvider::from_seed([2; 32]);
        let session = Uuid::from_bytes([7; 16]);
        let invitation = Invitation::issue(&owner, &TERMS,
            session, Contact::create(&guest, &TERMS).unwrap(), false, 1_000_000, 2_000_000).unwrap();
        invitation.check(&TERMS).unwrap();
        let json = serde_json::to_value(&invitation).unwrap();
        assert!(json.get("graph").is_some(), "saved invitations keep co-op's field name");
        let other = InvitationTerms { label: "other", ..TERMS };
        assert!(invitation.check(&other).is_err());
        assert!(invitation.guest_access(invitation.guest.peer(), false, false, 1_500_000).is_ok());
        assert!(invitation.guest_access(invitation.guest.peer(), true, false, 1_500_000).is_err());
        assert!(invitation.guest_access(invitation.guest.peer(), false, true, 1_500_000).is_err());
        assert!(invitation.guest_access(invitation.guest.peer(), false, false, 2_000_001).is_err());
        assert!(Invitation::issue(&owner, &TERMS, session,
            Contact::create(&owner, &TERMS).unwrap(), false, 1_000_000, 2_000_000).is_err());
        let read: Invitation = serde_json::from_value(json).unwrap();
        assert_eq!(read, invitation);
    }

    #[test]
    fn a_contact_names_the_device_carrier_under_its_label() {
        let guest = InMemoryProvider::from_seed([2; 32]);
        let contact = Contact::create(&guest, &TERMS).unwrap();
        assert_eq!(contact.root(), guest.master_public_key().to_bytes());
        assert_eq!(
            contact.peer(),
            guest.carrier(TERMS.label).unwrap().public_key().to_bytes()
        );
        assert_ne!(contact.peer(), contact.root(), "the carrier is the device's, not the persona's");
        let (persona, device) = guest.documents(TERMS.label).unwrap();
        assert!(Contact::from_documents("other", persona, device).is_err());
    }

    #[test]
    fn a_version_1_contact_invitation_or_card_is_refused_with_a_reason() {
        let v1 = serde_json::json!({"version": 1, "binding": {"master": [0], "derived": [0]}});
        let error = serde_json::from_value::<Contact>(v1).unwrap_err().to_string();
        assert!(error.contains(INVITE_AGAIN), "{error}");
        let card = serde_json::json!({
            "version": 1,
            "graph": Uuid::nil(),
            "owner": {"version": 1, "binding": {}},
            "ticket": "t",
        });
        let error = serde_json::from_value::<Card>(card).unwrap_err().to_string();
        assert!(error.contains(INVITE_AGAIN), "{error}");
    }
}
