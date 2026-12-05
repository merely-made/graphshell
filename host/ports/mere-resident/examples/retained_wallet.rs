// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0
//! Receipt helper, isolated profile only: the owner's own step before the
//! resident starts. Stages the wallet and a key epoch for the persona whose
//! profile master public key is given, under WALLET_DIR; nothing is created
//! implicitly by the resident. Prints the persona UUID the key computes.
//! Usage: `retained_wallet WALLET_DIR MASTER_PUBLIC_KEY_HEX` (64 hex digits).
fn main() {
    let root = std::path::PathBuf::from(std::env::args().nth(1).expect("wallet directory"));
    let hex = std::env::args().nth(2).expect("master public key");
    let master = parse_key(&hex).expect("64 hex digits");
    let owner = personae::carry::PersonaChainRoot(master);
    // The resident opens this wallet in its own process through the OS slot.
    // Examples build with castellan's `test-support`, which has no implicit
    // DPAPI, so the slot is named here. Elsewhere the store is the platform's
    // installed one, or the wallet is refused (custody D5).
    #[cfg(windows)]
    castellan::custody::os_kek::install_os_kek_store(&root, std::sync::Arc::new(castellan::custody::os_kek::Dpapi));
    castellan::custody::wallet::ensure_wallet_state(&root, owner, "Retained receipt")
        .expect("the wallet is staged");
    println!("staged persona {}", owner.persona_id().as_uuid());
}

fn parse_key(hex: &str) -> Option<[u8; 32]> {
    let hex = hex.trim().as_bytes();
    if hex.len() != 64 {
        return None;
    }
    let mut key = [0u8; 32];
    for (byte, pair) in key.iter_mut().zip(hex.chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(key)
}
