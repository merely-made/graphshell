use std::io::{BufRead, Write};
use std::path::PathBuf;

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let usage = "usage: coop_fixture_custodian <new-directory> <profile>";
    let root = PathBuf::from(args.next().ok_or(usage)?);
    let profile = args
        .next()
        .ok_or(usage)?
        .into_string()
        .map_err(|_| "non-UTF-8 profile")?;
    if args.next().is_some() || !root.is_absolute() {
        return Err(usage.into());
    }
    std::fs::create_dir(&root).map_err(|e| format!("fixture requires a new directory: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
    }
    let stdin = std::io::stdin();
    let mut stdin = stdin.lock();
    let mut passphrase = String::new();
    stdin
        .read_line(&mut passphrase)
        .map_err(|e| e.to_string())?;
    let passphrase = passphrase.trim_end_matches(['\r', '\n']);
    if passphrase.is_empty() {
        return Err("the first line of stdin must be the vault passphrase".into());
    }
    let grants = djinn_custodian::policy::djinn_grants("none", "none");
    let mut seed = [0u8; 32];
    seed[..16].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    seed[16..].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    let fixture = djinn_custodian::fixture::start(
        &root,
        djinn_custodian::fixture::Spec {
            passphrase,
            profiles: &[(profile.as_str(), profile.as_str(), seed)],
            grants,
            consent: "deny",
            mechanism: None,
        },
    )?;
    let owner = personae::carry::PersonaChainRoot(personae::Ed25519Keypair::from_seed(seed).public_key().to_bytes());
    let persona = owner.persona_id();
    castellan::custody::wallet::create_wallet_padlock_with_passphrase(&fixture.wallet, passphrase)
        .map_err(|error| error.to_string())?;
    castellan::custody::wallet::ensure_wallet_state(&fixture.wallet, owner, "Co-op fixture")
        .map_err(|error| error.to_string())?;
    let ready = serde_json::json!({
        "ready": true, "pid": std::process::id(), "profile": profile,
        "persona": persona.as_uuid(),
        "client_file": fixture.client_file, "custody": "fixture-custodian",
        "grants": "djinn-grants.json.in, consent none", "synthetic": true,
    });
    let mut out = std::io::stdout().lock();
    writeln!(out, "{ready}")
        .and_then(|()| out.flush())
        .map_err(|e| e.to_string())?;
    let mut line = String::new();
    while stdin.read_line(&mut line).map_err(|e| e.to_string())? > 0 && line.trim() != "quit" {
        line.clear();
    }
    Ok(())
}
