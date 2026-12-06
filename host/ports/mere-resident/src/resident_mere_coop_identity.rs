// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! The attached resident owns the co-op authority. The custodian retains its signing keys.

use castellan_client::custody::{CustodyEpoch, KeySource};
use dramatis_resident::custody_host::ResidentCustody;
use graphshell_host::coop;
use insigne::DerivedKeyAttestation;
use insigne::delegation::{
    CapabilityScope, DelegationCertificate, DelegationRevocation, SignedDelegationCertificate,
    SignedDelegationRevocation, delegation_signing_salt,
};
use pandect::SessionId;
use personae::IdentityProvider;
use personae::{Ed25519Keypair, Ed25519PublicKey, IdentityError};
use std::sync::Arc;

pub(crate) struct OwnerIdentity {
    custody: Arc<dyn ResidentCustody>,
    scope_id: uuid::Uuid,
    terms: coop::InvitationTerms,
    allow_edit: bool,
    master: Ed25519PublicKey,
    epoch: Option<CustodyEpoch>,
}

impl OwnerIdentity {
    pub(crate) fn bind(
        custody: Arc<dyn ResidentCustody>,
        graph: SessionId,
    ) -> Result<Self, String> {
        Self::scoped(custody, *graph.as_uuid(), coop::TERMS, true)
    }

    pub(crate) fn for_search(
        custody: Arc<dyn ResidentCustody>,
        mere: uuid::Uuid,
    ) -> Result<Self, String> {
        Self::scoped(custody, mere, crate::remote_search::TERMS, false)
    }

    fn scoped(
        custody: Arc<dyn ResidentCustody>,
        scope_id: uuid::Uuid,
        terms: coop::InvitationTerms,
        allow_edit: bool,
    ) -> Result<Self, String> {
        let epoch = custody
            .custody_epoch()
            .map_err(|error| format!("co-op custody: {error:?}"))?;
        let master = custody.master_public_key();
        let identity = Self {
            custody,
            scope_id,
            terms,
            allow_edit,
            master,
            epoch,
        };
        if !identity.current() {
            return Err("Unlock the identity before using invitations".into());
        }
        Ok(identity)
    }

    pub(crate) fn current(&self) -> bool {
        !self.custody.is_locked()
            && self.custody.master_public_key() == self.master
            && self
                .custody
                .custody_epoch()
                .is_ok_and(|epoch| epoch == self.epoch)
    }

    fn sign(
        &self,
        scope: &CapabilityScope,
        message: &[u8],
    ) -> Result<(DerivedKeyAttestation, Vec<u8>), String> {
        let mut permitted = self.terms.scope(self.master.to_bytes(), self.scope_id);
        if self.allow_edit && scope.actions.contains("edit") {
            permitted.actions.insert("edit".into());
        }
        if scope != &permitted || !self.current() {
            return Err("invitation signing authority unavailable".into());
        }
        let salt = delegation_signing_salt(scope);
        let attestation = self
            .custody
            .attest(KeySource::Persona, None, &salt)
            .map_err(|error| format!("invitation signing key: {error:?}"))?;
        let (public_key, signature) = self
            .custody
            .sign_delegation(self.terms.domain, &salt, message)
            .map_err(|error| format!("co-op signature: {error:?}"))?;
        let checked = attestation
            .check(&salt)
            .map_err(|error| error.to_string())?;
        if !self.current()
            || checked.master() != &self.master.to_bytes()
            || checked.derived() != &public_key
        {
            return Err("invitation signing authority changed".into());
        }
        Ok((attestation, signature))
    }

    fn check_transport(&self, salt: &[u8]) -> Result<(), IdentityError> {
        if salt != self.terms.salt {
            return Err(IdentityError::DerivationFailed(
                "not this invitation transport salt".into(),
            ));
        }
        if !self.current() {
            return Err(IdentityError::Locked);
        }
        Ok(())
    }
}

impl IdentityProvider for OwnerIdentity {
    fn master_public_key(&self) -> Ed25519PublicKey {
        self.master
    }

    fn derive_keypair(&self, salt: &[u8]) -> Result<Ed25519Keypair, IdentityError> {
        self.check_transport(salt)?;
        let key = self.custody.derive_keypair(salt)?;
        self.check_transport(salt)?;
        Ok(key)
    }

    fn attest_derived_key(&self, salt: &[u8]) -> Result<DerivedKeyAttestation, IdentityError> {
        self.check_transport(salt)?;
        let attestation = self.custody.attest_derived_key(salt)?;
        self.check_transport(salt)?;
        Ok(attestation)
    }
}

impl coop::Signer for OwnerIdentity {
    fn certificate(
        &self,
        value: DelegationCertificate,
    ) -> Result<SignedDelegationCertificate, String> {
        let (signer, signature) = self.sign(&value.scope, &value.signing_bytes())?;
        Ok(SignedDelegationCertificate::from_parts(
            value, signer, signature,
        ))
    }

    fn revocation(
        &self,
        value: DelegationRevocation,
    ) -> Result<SignedDelegationRevocation, String> {
        let (signer, signature) = self.sign(&value.scope, &value.signing_bytes())?;
        Ok(SignedDelegationRevocation::from_parts(
            value, signer, signature,
        ))
    }
}
