// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The Graphshell application's identity: the persona in use, as djinn
//! releases it.
//!
//! Section 3 puts this here and nowhere else. `graphshell-client` stays
//! transport-independent and takes **no** Personae dependency — a client that
//! carried an identity would be a client that could only run where that
//! identity lives, which is the opposite of the portable boundary. The
//! *application* composes Personae; the protocol crates never see it.
//!
//! ## Through djinn (dramatis repo plan, D5, D11, D12)
//!
//! Graphshell opens no vault. Its session keys are namespaced derived keys
//! djinn keeps and signs with on the custody route, each with the master's
//! attestation; neither they nor the master leave djinn (persona document
//! D92, D95). With djinn absent or Locked the identity is
//! pending ([`castellan_client::custody_client::CustodyClientError::is_pending`]),
//! never a key of Graphshell's own: a peer pins the key it reached, and a
//! silently different one is indistinguishable from an impostor. The vault
//! and the profile selection this module once held moved to djinn in DR-C.
//!
//! ## Selection
//!
//! The profile is the **family choice**, which djinn resolves beside the
//! shared vault. `GRAPHSHELL_PROFILE` ([`env_profile`]) sits above the family
//! ladder as this application's own override, for a host that genuinely
//! should speak as someone else (a receipt run, a second resident on one
//! machine); djinn honours it when it resolves.

use dramatis::view::VaultProtectionView;
use insigne::DerivedKeyAttestation;
use personae::vault::ProfileId;
use std::sync::Arc;

use personae::{
    Ed25519Keypair, Ed25519PublicKey, IdentityError, IdentityProvider, RetainedKeys,
    RetainedSigner,
};

use castellan_client::custody_identity::CustodyIdentity;

// This public client contract uses Dramatis's profile selection implementation.
pub use dramatis::authentication::{PROFILE_ENV, env_profile};

/// The derivation salt for one session's endpoint key.
pub fn session_salt(session: &str) -> Vec<u8> {
    format!("graphshell/endpoint-session/{session}").into_bytes()
}

/// The persona Graphshell speaks as, holding only the session keys djinn
/// released for it.
pub struct GraphshellIdentity {
    keys: RetainedKeys,
    profile: ProfileId,
    protection: VaultProtectionView,
}

impl GraphshellIdentity {
    /// The persona `identity` speaks as, with the session keys of
    /// `sessions`, which sign in djinn. A pending identity (djinn absent or
    /// Locked) is an error the caller shows as pending, never a reason to
    /// mint a key of its own.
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
        let keys = RetainedKeys::kept_elsewhere(master, attested, Arc::new(SignsInCustody(identity)))?;
        Ok(Self::from_keys(keys, profile, protection))
    }

    /// Wrap keys already released, for a host that asked for them itself.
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

    /// The profile this identity speaks as.
    pub fn profile(&self) -> &ProfileId {
        &self.profile
    }

    /// What protects the key at rest, as djinn reports it — shown, never
    /// guessed.
    pub fn protection(&self) -> VaultProtectionView {
        self.protection
    }

    /// The durable identity a remote peer pins.
    pub fn master_public_key(&self) -> Ed25519PublicKey {
        self.keys.master_public_key()
    }

    /// The derivation salt for one session's endpoint key.
    pub fn session_salt(session: &str) -> Vec<u8> {
        session_salt(session)
    }

    /// A session's endpoint key, derived from the profile identity.
    ///
    /// The same shape Turnstone's projection endpoint uses: a session acts
    /// under its own key rather than the master, so a compromised session key
    /// is not the profile. The key signs where it is kept and is never handed
    /// out (persona document D95). Locked for a session djinn did not release.
    pub fn session_key(&self, session: &str) -> Result<Ed25519PublicKey, IdentityError> {
        self.keys.derived_public_key(&session_salt(session))
    }

    /// Sign `message` with a session's key: its public half and the signature.
    pub fn sign_as_session(
        &self,
        session: &str,
        message: &[u8],
    ) -> Result<([u8; 32], [u8; 64]), IdentityError> {
        self.keys.sign_derived(&session_salt(session), message)
    }

    /// **The endpoint-key proof.** A master-signed attestation that this
    /// session's derived key belongs to this profile.
    ///
    /// This is what replaces the `endpoint_subject` field deleted in G5a.1. A
    /// key asserted in one's own frame proves nothing; an attestation is
    /// checkable against the master identity the carrier authenticated, which
    /// is what lets a client believe that the session key it is talking to and
    /// the peer its transport proved are the same party.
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

/// A session key signs where djinn keeps it.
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

    /// Session keys released for `sessions`, as djinn releases them.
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

        // The proof binds that key to this profile's master.
        let attestation = identity.attest_session_key("s1").unwrap();
        let master = identity.master_public_key();
        let proved = verify_session_key(&attestation, master, "s1").expect("the proof verifies");
        assert_eq!(proved.to_bytes(), first.to_bytes());

        // It does not verify for another session...
        assert!(
            verify_session_key(&attestation, master, "s2").is_none(),
            "a proof is bound to its session"
        );
        // ...nor against a master the carrier did not authenticate.
        let impostor = Ed25519Keypair::from_seed([9; 32]).public_key();
        assert!(
            verify_session_key(&attestation, impostor, "s1").is_none(),
            "a proof is worthless against the wrong identity"
        );
    }

    #[test]
    fn a_session_djinn_did_not_release_is_locked_not_invented() {
        // Graphshell must not invent a key: a peer pins the one it reached.
        let (_, identity) = released(&["s1"]);
        assert!(matches!(
            identity.session_key("s2"),
            Err(IdentityError::Locked)
        ));
    }
}
