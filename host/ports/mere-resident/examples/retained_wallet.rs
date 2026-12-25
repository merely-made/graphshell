fn main() {
    let root = std::path::PathBuf::from(std::env::args().nth(1).expect("wallet directory"));
    let hex = std::env::args().nth(2).expect("master public key");
    let master = parse_key(&hex).expect("64 hex digits");
    let owner = personae::carry::PersonaChainRoot(master);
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
