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
    wallet: std::path::PathBuf,
    label: &'static str,
    permitted: CapabilityScope,
    allow_edit: bool,
    master: Ed25519PublicKey,
    epoch: Option<CustodyEpoch>,
}

impl OwnerIdentity {
    pub(crate) fn bind(
        custody: Arc<dyn ResidentCustody>,
        wallet: std::path::PathBuf,
        graph: SessionId,
    ) -> Result<Self, String> {
        Self::scoped(custody, wallet, *graph.as_uuid(), coop::TERMS, true)
    }

    pub(crate) fn for_search(
        custody: Arc<dyn ResidentCustody>,
        wallet: std::path::PathBuf,
        mere: uuid::Uuid,
    ) -> Result<Self, String> {
        Self::scoped(custody, wallet, mere, crate::remote_search::TERMS, false)
    }

    /// Signs a friend's permission to read pages through the computer with this key.
    pub(crate) fn for_reading(
        custody: Arc<dyn ResidentCustody>,
        wallet: std::path::PathBuf,
        computer: &[u8; 32],
    ) -> Result<Self, String> {
        let owner = custody.master_public_key().to_bytes();
        let scope = friend_reads::scope(&owner, computer);
        Self::permitting(custody, wallet, crate::friend_reading::LABEL, scope, false)
    }

    fn scoped(
        custody: Arc<dyn ResidentCustody>,
        wallet: std::path::PathBuf,
        scope_id: uuid::Uuid,
        terms: coop::InvitationTerms,
        allow_edit: bool,
    ) -> Result<Self, String> {
        let permitted = terms.scope(custody.master_public_key().to_bytes(), scope_id);
        Self::permitting(custody, wallet, terms.label, permitted, allow_edit)
    }

    fn permitting(
        custody: Arc<dyn ResidentCustody>,
        wallet: std::path::PathBuf,
        label: &'static str,
        permitted: CapabilityScope,
        allow_edit: bool,
    ) -> Result<Self, String> {
        let epoch = custody
            .custody_epoch()
            .map_err(|error| format!("co-op custody: {error:?}"))?;
        let master = custody.master_public_key();
        let identity = Self {
            custody,
            wallet,
            label,
            permitted,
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
        let mut permitted = self.permitted.clone();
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
            .sign_delegation(&scope.domain, &salt, message)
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

    fn party_for(&self, label: &str) -> Result<ResidentParty, String> {
        if label != self.label {
            return Err("not this invitation's label".into());
        }
        if !self.current() {
            return Err("Unlock the identity before using invitations".into());
        }
        Ok(ResidentParty::new(Arc::clone(&self.custody), self.wallet.clone()))
    }
}

pub(crate) fn wallet_root(
    custody: &dyn ResidentCustody,
    data_root: &std::path::Path,
) -> std::path::PathBuf {
    custody.wallet_dir().unwrap_or_else(|| data_root.to_path_buf())
}

pub(crate) struct ResidentParty {
    custody: Arc<dyn ResidentCustody>,
    wallet: std::path::PathBuf,
}

impl ResidentParty {
    pub(crate) fn new(custody: Arc<dyn ResidentCustody>, wallet: std::path::PathBuf) -> Self {
        Self { custody, wallet }
    }

    fn wallet(&self) -> std::path::PathBuf {
        self.wallet.clone()
    }

    fn persona(&self) -> personae::PersonaId {
        personae::PersonaId::for_master(&self.custody.persona_public_key().to_bytes())
    }
}

impl coop::InvitationParty for ResidentParty {
    fn documents(&self, label: &str) -> Result<(String, String), String> {
        let entry = castellan_client::custody::DeviceEntry {
            label: label.into(),
            author: false,
            carrier: true,
            agree: false,
            services: Vec::new(),
        };
        let published = (self.custody)
            .publish_device_entries(&self.wallet(), self.persona(), self.custody.device_label().as_deref(), &[entry])
            .map_err(|refusal| format!("publish this device's carrier: {refusal}"))?;
        graphshell_host::invitation::this_device(published.persona, published.devices, published.tag)
    }

    fn carrier(&self, label: &str) -> Result<personae::DeviceKeypair, String> {
        use personae::DeviceKeyProvider;
        let keys = dramatis_resident::custody_host::ResidentDeviceKeys::new(
            Arc::clone(&self.custody),
            self.wallet(),
            self.custody.device_label(),
        );
        (keys.device_carrier(self.persona(), label.as_bytes()))
            .map_err(|error| format!("this device's carrier: {error}"))
    }
}

impl IdentityProvider for OwnerIdentity {
    fn master_public_key(&self) -> Ed25519PublicKey {
        self.master
    }

    fn derive_keypair(&self, _salt: &[u8]) -> Result<Ed25519Keypair, IdentityError> {
        Err(IdentityError::DerivationFailed(
            "an invitation owner releases no key (persona document D92)".into(),
        ))
    }

    fn attest_derived_key(&self, _salt: &[u8]) -> Result<DerivedKeyAttestation, IdentityError> {
        Err(IdentityError::DerivationFailed(
            "an invitation owner attests no carrier (persona document D94)".into(),
        ))
    }
}

impl coop::InvitationParty for OwnerIdentity {
    fn documents(&self, label: &str) -> Result<(String, String), String> {
        self.party_for(label)?.documents(label)
    }

    fn carrier(&self, label: &str) -> Result<personae::DeviceKeypair, String> {
        self.party_for(label)?.carrier(label)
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
