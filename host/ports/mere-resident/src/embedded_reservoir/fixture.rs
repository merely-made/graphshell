//! A disposable identity for other crates' application-door checks.
use super::*;
use castellan::authority::PersonaeHost;
use castellan::custody::wallet::ensure_wallet_state;
use castellan::custody::{IdentityVault, InMemoryStorage, Profile, os_kek};
use dramatis::view::VaultProtectionView;
use personae::{Ed25519Keypair, carry::PersonaChainRoot};

pub fn temporary_host(
    root: &std::path::Path,
    seed: [u8; 32],
) -> Result<Arc<dyn ResidentCustody>, String> {
    let owner = PersonaChainRoot(Ed25519Keypair::from_seed(seed).public_key().to_bytes());
    os_kek::install_memory_os_kek(root);
    ensure_wallet_state(root, owner, "Test person").map_err(|e| e.to_string())?;
    let host = PersonaeHost::new(
        IdentityVault::with_profile(
            InMemoryStorage::new(),
            Profile::new(
                ProfileId("test-user".into()),
                "Test person",
                Ed25519Keypair::from_seed(seed),
            ),
        ),
        None,
        VaultProtectionView::Ephemeral,
    );
    Ok(Arc::new(host))
}
