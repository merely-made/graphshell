// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use std::path::Path;

use castellan::custody::wallet::{
    WalletUnlock, add_wallet_passphrase_slot, ensure_wallet_state, unlock_wallet_with_passphrase,
};
use personae::carry::PersonaChainRoot;

const PASSPHRASE: &str = "public reservoir receipt wallet";

/// The parent owns this temporary wallet. Each child can release the same
/// epoch using its passphrase without relying on a desktop keyring.
pub fn provision(root: &Path, owner: PersonaChainRoot) {
    castellan::custody::os_kek::install_memory_os_kek(root);
    ensure_wallet_state(root, owner, "Reservoir receipt").unwrap();
    add_wallet_passphrase_slot(root, &WalletUnlock::Os, PASSPHRASE).unwrap();
}

pub fn unlock(root: &Path) {
    assert!(unlock_wallet_with_passphrase(root, PASSPHRASE).unwrap());
}
