use std::path::Path;
use std::sync::Arc;

use castellan::authority::PersonaeHost;
use castellan::custody::{IdentityVault, InMemoryStorage, Profile, os_kek, wallet};
use dramatis::view::VaultProtectionView;
use dramatis_resident::custody_host::ResidentCustody;
use personae::carry::PersonaChainRoot;
use personae::{Ed25519Keypair, PersonaId, ProfileId};

fn chain_root(seed: [u8; 32]) -> PersonaChainRoot {
    PersonaChainRoot(Ed25519Keypair::from_seed(seed).public_key().to_bytes())
}

pub fn start_wallet(root: &Path, seed: [u8; 32], device: &str) -> Result<PersonaId, String> {
    let chain = chain_root(seed);
    let persona = chain.persona_id();
    os_kek::install_memory_os_kek(root);
    wallet::ensure_wallet_state(root, chain, device).map_err(|error| error.to_string())?;
    Ok(persona)
}

#[must_use]
pub fn in_memory(profile: &str, name: &str, seed: [u8; 32]) -> Arc<dyn ResidentCustody> {
    let profile = Profile::new(
        ProfileId(profile.into()),
        name,
        Ed25519Keypair::from_seed(seed),
    );
    Arc::new(PersonaeHost::new(
        IdentityVault::with_profile(InMemoryStorage::new(), profile),
        None,
        VaultProtectionView::Ephemeral,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wallet_and_the_vault_belong_to_the_same_person() {
        let root = tempfile::tempdir().unwrap();
        let seed = [0x57; 32];
        let persona = start_wallet(root.path(), seed, "Reader").unwrap();
        assert_eq!(persona, chain_root(seed).persona_id());
        let custody = in_memory("reader", "Reader", seed);
        assert_eq!(custody.current_profile_id(), ProfileId("reader".into()));
    }
}
