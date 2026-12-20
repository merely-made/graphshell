use std::path::Path;

use castellan::custody::wallet::{
    WalletUnlock, add_wallet_passphrase_slot, ensure_wallet_state, unlock_wallet_with_passphrase,
};
use personae::carry::PersonaChainRoot;

const PASSPHRASE: &str = "public reservoir receipt wallet";

pub fn provision(root: &Path, owner: PersonaChainRoot) {
    castellan::custody::os_kek::install_memory_os_kek(root);
    ensure_wallet_state(root, owner, "Reservoir receipt").unwrap();
    add_wallet_passphrase_slot(root, &WalletUnlock::Os, PASSPHRASE).unwrap();
}

pub fn unlock(root: &Path) {
    assert!(unlock_wallet_with_passphrase(root, PASSPHRASE).unwrap());
}
