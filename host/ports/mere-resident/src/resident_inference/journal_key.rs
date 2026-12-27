const OWN_JOURNAL_LABEL: &[u8] = b"inference-journal";
const OWN_JOURNAL_CONTEXT: &str = "mere.djinn 2026-12-25 inference journal on a joined machine v1";

/// Whose journal this is, and the key to this machine's own file of it. A machine that
/// joined holds no main key, so it makes that key from its own (machine joining D2).
pub fn journal_identity<P: personae::IdentityProvider + ?Sized>(
    identity: &P,
    own: Option<&dyn personae::DeviceKeyProvider>,
) -> Result<([u8; 32], [u8; 32]), String> {
    let persona = identity.persona_public_key().to_bytes();
    // A joined machine names the persona's key as its main key, so only asking tells the two apart.
    match identity.derive_secret(super::INFERENCE_DATA_SALT) {
        Ok(key) => return Ok((persona, *key)),
        Err(personae::IdentityError::NoMaster) => {},
        Err(error) => return Err(error.to_string()),
    }
    let own = own.ok_or("this machine holds no main key and was given no key of its own")?;
    let own = own.agreement_key(personae::PersonaId::for_master(&persona), OWN_JOURNAL_LABEL);
    let own = own.map_err(|error| error.to_string())?;
    Ok((persona, blake3::derive_key(OWN_JOURNAL_CONTEXT, &*own.secret())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers as a joined machine's custody does, or as one whose owner said no.
    struct Without(personae::Ed25519PublicKey, fn() -> personae::IdentityError);

    impl personae::IdentityProvider for Without {
        fn master_public_key(&self) -> personae::Ed25519PublicKey {
            self.0
        }
        fn derive_keypair(
            &self,
            _: &[u8],
        ) -> Result<personae::Ed25519Keypair, personae::IdentityError> {
            Err(self.1())
        }
        fn attest_derived_key(
            &self,
            _: &[u8],
        ) -> Result<insigne::DerivedKeyAttestation, personae::IdentityError> {
            Err(self.1())
        }
    }

    #[test]
    fn a_joined_machine_opens_its_journal_with_its_own_key() {
        use personae::{IdentityProvider as _, InMemoryDeviceKeys, InMemoryProvider};
        let main = InMemoryProvider::from_seed([0x51; 32]);
        let persona = main.master_public_key();
        let from_main = *main.derive_secret(crate::resident_inference::INFERENCE_DATA_SALT).unwrap();
        assert_eq!(journal_identity(&main, None), Ok((persona.to_bytes(), from_main)));

        let joined = Without(persona, || personae::IdentityError::NoMaster);
        assert!(journal_identity(&joined, None).is_err());
        let own = InMemoryDeviceKeys::from_seed([0x53; 32]);
        let (whose, key) = journal_identity(&joined, Some(&own)).unwrap();
        assert_eq!(whose, persona.to_bytes(), "the journal is the persona's");
        assert_ne!(key, from_main);
        assert_eq!(journal_identity(&joined, Some(&own)).unwrap().1, key, "and stays the same");
        let other = InMemoryDeviceKeys::from_seed([0x54; 32]);
        assert_ne!(journal_identity(&joined, Some(&other)).unwrap().1, key);
        let declined = Without(persona, || personae::IdentityError::Backend("consent-denied".into()));
        assert!(journal_identity(&declined, Some(&own)).is_err(), "a no opens no second journal");
    }
}
