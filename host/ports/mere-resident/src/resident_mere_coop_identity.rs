use castellan_client::custody::{CustodyEpoch, CustodyRefusal, DeviceEntry, KeySource};
use dramatis_resident::custody_host::ResidentCustody;
use graphshell_host::coop;
use graphshell_host::invitation::signing_label;
use insigne::DerivedKeyAttestation;
use insigne::document::persona::PersonaDocument;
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
    /// The key that signs this person's list of machines, which invitations are made out from.
    root: Ed25519PublicKey,
    epoch: Option<CustodyEpoch>,
    /// Whether the machine may sign with its own key, which its documents then name.
    machine_signs: bool,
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
        let root = listed_root(custody.as_ref(), &wallet)?;
        let scope = friend_reads::scope(&root.to_bytes(), computer);
        let mut identity = Self::permitting(custody, wallet, crate::friend_reading::LABEL, scope, false)?;
        identity.root = root;
        identity.machine_signs = true;
        Ok(identity)
    }

    fn scoped(
        custody: Arc<dyn ResidentCustody>,
        wallet: std::path::PathBuf,
        scope_id: uuid::Uuid,
        terms: coop::InvitationTerms,
        allow_edit: bool,
    ) -> Result<Self, String> {
        let root = listed_root(custody.as_ref(), &wallet)?;
        let permitted = terms.scope(root.to_bytes(), scope_id);
        let mut identity = Self::permitting(custody, wallet, terms.label, permitted, allow_edit)?;
        identity.root = root;
        identity.machine_signs = true;
        Ok(identity)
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
            root: master,
            epoch,
            machine_signs: false,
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

    /// Whether custody still lists this machine.
    pub(crate) fn listed(&self) -> bool {
        let party = ResidentParty::new(Arc::clone(&self.custody), self.wallet.clone());
        self.custody
            .documents(&self.wallet, Some(party.persona()))
            .map_err(|refusal| refusal.to_string())
            .and_then(|held| graphshell_host::invitation::this_device(held.persona, held.devices, held.tag))
            .is_ok()
    }

    /// This machine's own key for signing these invitations.
    pub(crate) fn machine_key(&self) -> Result<[u8; 32], String> {
        self.with_machine_key(|custody, wallet, persona, device, label| {
            custody.device_author_key(wallet, persona, device, label)
        })
    }

    fn sign_as_machine(&self, message: &[u8]) -> Result<Vec<u8>, String> {
        self.with_machine_key(|custody, wallet, persona, device, label| {
            custody.device_author_sign(wallet, persona, device, label, message)
        })
        .map(|(_, signature)| signature)
    }

    fn with_machine_key<T>(
        &self,
        ask: impl FnOnce(
            &dyn ResidentCustody,
            &std::path::Path,
            personae::PersonaId,
            Option<&str>,
            &[u8],
        ) -> Result<T, CustodyRefusal>,
    ) -> Result<T, String> {
        if !self.machine_signs {
            return Err("this permission needs the main key".into());
        }
        let persona = personae::PersonaId::for_master(&self.custody.persona_public_key().to_bytes());
        let device = self.custody.device_label();
        let label = signing_label(self.label);
        ask(self.custody.as_ref(), &self.wallet, persona, device.as_deref(), label.as_bytes())
            .map_err(|refusal| format!("this machine's invitation key: {refusal}"))
    }

    /// Signs as `issuer`: the main key's delegation key, or this machine's own key, which
    /// vouches for itself here and is vouched for by the owner's documents.
    fn sign(
        &self,
        issuer: &[u8; 32],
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
        if issuer != &self.master.to_bytes() {
            if issuer != &self.machine_key()? {
                return Err("another machine signed this invitation".into());
            }
            let itself = DerivedKeyAttestation::message(issuer, issuer, &salt);
            let itself = self.sign_as_machine(&itself)?;
            let attestation = DerivedKeyAttestation::from_parts(*issuer, *issuer, itself);
            return Ok((attestation, self.sign_as_machine(message)?));
        }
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

/// The key the newest list in custody is signed with. A joined machine's custody names the
/// persona's key as its main key, and a persona with recovery words signs with another.
fn listed_root(custody: &dyn ResidentCustody, wallet: &std::path::Path) -> Result<Ed25519PublicKey, String> {
    let persona = personae::PersonaId::for_master(&custody.persona_public_key().to_bytes());
    let held = custody.documents(wallet, Some(persona)).map_err(|refusal| refusal.to_string())?;
    let Some(list) = held.persona else {
        return Ok(custody.master_public_key());
    };
    let list = PersonaDocument::parse_signed(&list).map_err(|error| error.to_string())?;
    Ed25519PublicKey::from_bytes(list.document().signing_key()).map_err(|error| error.to_string())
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

    fn publish(&self, entries: Vec<DeviceEntry>) -> Result<(String, String), String> {
        let published = (self.custody)
            .publish_device_entries(&self.wallet(), self.persona(), self.custody.device_label().as_deref(), &entries)
            .map_err(|refusal| format!("publish this device's carrier: {refusal}"))?;
        graphshell_host::invitation::this_device(published.persona, published.devices, published.tag)
    }
}

/// One label's entry: the key that signs, or the one that carries the connection.
fn entry(label: String, signs: bool) -> DeviceEntry {
    DeviceEntry {
        label,
        author: signs,
        carrier: !signs,
        agree: false,
        services: Vec::new(),
    }
}

impl coop::InvitationParty for ResidentParty {
    fn documents(&self, label: &str) -> Result<(String, String), String> {
        self.publish(vec![entry(label.into(), false)])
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
        self.root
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
        let party = self.party_for(label)?;
        let signing = self.machine_signs.then(|| entry(signing_label(label), true));
        party.publish(std::iter::once(entry(label.into(), false)).chain(signing).collect())
    }

    fn carrier(&self, label: &str) -> Result<personae::DeviceKeypair, String> {
        self.party_for(label)?.carrier(label)
    }
}

impl coop::Signer for OwnerIdentity {
    fn issuer(&self, label: &str) -> Result<[u8; 32], String> {
        self.party_for(label)?;
        let salt = delegation_signing_salt(&self.permitted);
        match self.custody.attest(KeySource::Persona, None, &salt) {
            Ok(_) => Ok(self.master.to_bytes()),
            // Only for want of a main key: a person's no to using it stays a no.
            Err(refusal) if self.machine_signs && refusal.is_no_main_key() => self.machine_key(),
            Err(refusal) => Err(format!("invitation signing key: {refusal:?}")),
        }
    }

    fn certificate(
        &self,
        value: DelegationCertificate,
    ) -> Result<SignedDelegationCertificate, String> {
        let (signer, signature) = self.sign(&value.issuer, &value.scope, &value.signing_bytes())?;
        Ok(SignedDelegationCertificate::from_parts(
            value, signer, signature,
        ))
    }

    fn revocation(
        &self,
        value: DelegationRevocation,
    ) -> Result<SignedDelegationRevocation, String> {
        let (signer, signature) = self.sign(&value.issuer, &value.scope, &value.signing_bytes())?;
        Ok(SignedDelegationRevocation::from_parts(
            value, signer, signature,
        ))
    }
}
