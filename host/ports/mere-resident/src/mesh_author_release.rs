use insigne::DerivedKeyAttestation;
use personae::{Ed25519Keypair, Ed25519PublicKey, IdentityError, IdentityProvider};

pub struct HeldRelease {
    master: Ed25519PublicKey,
    persona: Ed25519PublicKey,
    keys: Vec<(Vec<u8>, Ed25519Keypair, DerivedKeyAttestation)>,
}

impl HeldRelease {
    pub fn capture<P: IdentityProvider + ?Sized>(
        provider: &P,
        salts: &[Vec<u8>],
    ) -> Result<Self, IdentityError> {
        let keys = salts
            .iter()
            .map(|salt| {
                Ok((
                    salt.clone(),
                    provider.derive_keypair(salt)?,
                    provider.attest_derived_key(salt)?,
                ))
            })
            .collect::<Result<_, IdentityError>>()?;
        Ok(Self {
            master: provider.master_public_key(),
            persona: provider.persona_public_key(),
            keys,
        })
    }

    fn find(
        &self,
        salt: &[u8],
    ) -> Result<&(Vec<u8>, Ed25519Keypair, DerivedKeyAttestation), IdentityError> {
        self.keys
            .iter()
            .find(|(held, _, _)| held == salt)
            .ok_or(IdentityError::Locked)
    }
}

impl IdentityProvider for HeldRelease {
    fn master_public_key(&self) -> Ed25519PublicKey {
        self.master
    }

    fn persona_public_key(&self) -> Ed25519PublicKey {
        self.persona
    }

    fn derive_keypair(&self, salt: &[u8]) -> Result<Ed25519Keypair, IdentityError> {
        self.find(salt).map(|(_, keypair, _)| keypair.clone())
    }

    fn attest_derived_key(&self, salt: &[u8]) -> Result<DerivedKeyAttestation, IdentityError> {
        self.find(salt)
            .map(|(_, _, attestation)| attestation.clone())
    }
}

#[cfg(test)]
mod tests {
    use personae::InMemoryProvider;

    use super::*;

    #[test]
    fn it_answers_its_salts_and_locks_the_rest() {
        let full = InMemoryProvider::from_seed([0x4d; 32]);
        let held = HeldRelease::capture(&full, &[b"mesh".to_vec()]).unwrap();
        assert_eq!(
            held.derive_keypair(b"mesh").unwrap().to_seed(),
            full.derive_keypair(b"mesh").unwrap().to_seed()
        );
        assert_eq!(held.master_public_key(), full.master_public_key());
        assert!(matches!(
            held.derive_keypair(b"other"),
            Err(IdentityError::Locked)
        ));
        assert!(matches!(
            held.attest_derived_key(b"other"),
            Err(IdentityError::Locked)
        ));
    }
}
