use dramatis::view::VaultProtectionView;
use insigne::DerivedKeyAttestation;
use personae::vault::ProfileId;
use std::sync::Arc;

use personae::{
    Ed25519Keypair, Ed25519PublicKey, IdentityError, IdentityProvider, RetainedKeys,
    RetainedSigner,
};

use castellan_client::custody_identity::CustodyIdentity;

pub use dramatis::authentication::{PROFILE_ENV, env_profile};

pub fn session_salt(session: &str) -> Vec<u8> {
    format!("graphshell/endpoint-session/{session}").into_bytes()
}

pub struct GraphshellIdentity {
    keys: RetainedKeys,
    profile: ProfileId,
    protection: VaultProtectionView,
}

impl GraphshellIdentity {
    pub fn from_custody(
        identity: Arc<CustodyIdentity>,
        sessions: &[&str],
    ) -> Result<Self, IdentityError> {
        let status = identity.connected_status();
        let profile = status.profile.clone().ok_or(IdentityError::Locked)?;
        let protection = status.protection;
        let attested = sessions
            .iter()
            .map(|session| {
                let salt = session_salt(session);
                identity.attest_derived_key(&salt).map(|proof| (salt, proof))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let master = identity.master_public_key();
        let persona = identity.persona_public_key();
        let keys = RetainedKeys::kept_elsewhere(master, attested, Arc::new(SignsInCustody(identity)))?
            .under(persona);
        Ok(Self::from_keys(keys, profile, protection))
    }

    pub fn from_keys(
        keys: RetainedKeys,
        profile: ProfileId,
        protection: VaultProtectionView,
    ) -> Self {
        Self {
            keys,
            profile,
            protection,
        }
    }

    pub fn profile(&self) -> &ProfileId {
        &self.profile
    }

    pub fn protection(&self) -> VaultProtectionView {
        self.protection
    }

    pub fn master_public_key(&self) -> Ed25519PublicKey {
        self.keys.master_public_key()
    }

    pub fn session_salt(session: &str) -> Vec<u8> {
        session_salt(session)
    }

    pub fn session_key(&self, session: &str) -> Result<Ed25519PublicKey, IdentityError> {
        self.keys.derived_public_key(&session_salt(session))
    }

    pub fn sign_as_session(
        &self,
        session: &str,
        message: &[u8],
    ) -> Result<([u8; 32], [u8; 64]), IdentityError> {
        self.keys.sign_derived(&session_salt(session), message)
    }

    pub fn attest_session_key(
        &self,
        session: &str,
    ) -> Result<DerivedKeyAttestation, IdentityError> {
        self.keys.attest_derived_key(&session_salt(session))
    }
}

impl IdentityProvider for GraphshellIdentity {
    fn master_public_key(&self) -> Ed25519PublicKey {
        self.keys.master_public_key()
    }

    fn persona_public_key(&self) -> Ed25519PublicKey {
        self.keys.persona_public_key()
    }

    fn derive_keypair(&self, salt: &[u8]) -> Result<Ed25519Keypair, IdentityError> {
        self.keys.derive_keypair(salt)
    }

    fn attest_derived_key(&self, salt: &[u8]) -> Result<DerivedKeyAttestation, IdentityError> {
        self.keys.attest_derived_key(salt)
    }

    fn derived_public_key(&self, salt: &[u8]) -> Result<Ed25519PublicKey, IdentityError> {
        self.keys.derived_public_key(salt)
    }

    fn sign_derived(
        &self,
        salt: &[u8],
        message: &[u8],
    ) -> Result<([u8; 32], [u8; 64]), IdentityError> {
        self.keys.sign_derived(salt, message)
    }
}

struct SignsInCustody(Arc<CustodyIdentity>);

impl RetainedSigner for SignsInCustody {
    fn sign_retained(&self, salt: &[u8], message: &[u8]) -> Result<[u8; 64], IdentityError> {
        self.0.sign_derived(salt, message).map(|(_, signature)| signature)
    }
}

pub fn verify_session_key(
    attestation: &DerivedKeyAttestation,
    expected_master: Ed25519PublicKey,
    session: &str,
) -> Option<Ed25519PublicKey> {
    let checked = attestation.check(&session_salt(session)).ok()?;
    if checked.master() != &expected_master.to_bytes() {
        return None;
    }
    Ed25519PublicKey::from_bytes(checked.derived()).ok()
}

#[cfg(test)]
mod tests {
    use personae::InMemoryProvider;

    use super::*;

    fn released(sessions: &[&str]) -> (InMemoryProvider, GraphshellIdentity) {
        let master = InMemoryProvider::from_seed([0x5e; 32]);
        let salts: Vec<Vec<u8>> = sessions.iter().map(|s| session_salt(s)).collect();
        let keys = RetainedKeys::capture(&master, &salts).unwrap();
        let identity = GraphshellIdentity::from_keys(
            keys,
            ProfileId("test".into()),
            VaultProtectionView::Passphrase,
        );
        (master, identity)
    }

    #[test]
    fn a_session_key_is_derived_stably_and_its_proof_verifies() {
        let (full, identity) = released(&["s1", "s2"]);

        let first = identity.session_key("s1").unwrap();
        let again = identity.session_key("s1").unwrap();
        let other = identity.session_key("s2").unwrap();
        assert_eq!(first, again, "the same session derives the same key");
        assert_ne!(first, other, "a different session is a different key");
        assert_eq!(
            identity.sign_as_session("s1", b"m").unwrap(),
            full.sign_derived(&session_salt("s1"), b"m").unwrap(),
            "the released key is the vault's own derivation"
        );
        assert!(
            identity.derive_keypair(&session_salt("s1")).is_err(),
            "the session key is never handed out"
        );

        let attestation = identity.attest_session_key("s1").unwrap();
        let master = identity.master_public_key();
        let proved = verify_session_key(&attestation, master, "s1").expect("the proof verifies");
        assert_eq!(proved.to_bytes(), first.to_bytes());

        assert!(
            verify_session_key(&attestation, master, "s2").is_none(),
            "a proof is bound to its session"
        );
        let impostor = Ed25519Keypair::from_seed([9; 32]).public_key();
        assert!(
            verify_session_key(&attestation, impostor, "s1").is_none(),
            "a proof is worthless against the wrong identity"
        );
    }

    #[test]
    fn a_session_djinn_did_not_release_is_locked_not_invented() {
        let (_, identity) = released(&["s1"]);
        assert!(matches!(
            identity.session_key("s2"),
            Err(IdentityError::Locked)
        ));
    }
}
