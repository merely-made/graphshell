//! Sign a command pack: `sign_pack <pack folder> <version> <SPDX licence> <key file>`.
//! The key file holds a 32-byte Ed25519 seed as hex.

use std::path::Path;

use command_packs::{Ed25519Keypair, Version, sign_pack};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [folder, version, licence, key] = args.as_slice() else {
        return Err("usage: sign_pack <pack folder> <version> <licence> <key file>".into());
    };
    let hex = std::fs::read_to_string(key).map_err(|e| format!("{key}: {e}"))?;
    let version = Version::parse(version).map_err(|e| e.to_string())?;
    let author = Ed25519Keypair::from_seed(seed(hex.trim())?);
    let path = sign_pack(Path::new(folder), version, licence, &author)?;
    println!("signed {}", path.display());
    Ok(())
}

fn seed(hex: &str) -> Result<[u8; 32], String> {
    let wrong = || "the key file must hold 64 hex digits".to_string();
    if hex.len() != 64 || !hex.is_ascii() {
        return Err(wrong());
    }
    let mut seed = [0; 32];
    for (byte, pair) in seed.iter_mut().zip(hex.as_bytes().chunks(2)) {
        let pair = std::str::from_utf8(pair).map_err(|_| wrong())?;
        *byte = u8::from_str_radix(pair, 16).map_err(|_| wrong())?;
    }
    Ok(seed)
}
