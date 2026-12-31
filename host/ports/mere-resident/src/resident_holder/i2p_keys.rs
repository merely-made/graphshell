use std::io::Write;
use std::path::Path;

use personae::UnassociatedKeypair;
use zeroize::Zeroize;

pub(super) const RECEIVING_KEY_FILE: &str = "receiving.key";
pub(super) const WEB_KEY_FILE: &str = "web.key";
const HEADER: &[u8] = b"mere-i2p-key-v1\n";
const SEAL_KEY_LEN: usize = 32;

pub(super) fn load_or_create_key(root: &Path, name: &str) -> Result<UnassociatedKeypair, String> {
    let dir = root.join("i2p");
    ensure_owner_dir(&dir)?;
    let path = dir.join(name);
    if path.exists() {
        return read_key(&path);
    }
    create_key(&dir, &path, name)
}

fn read_key(path: &Path) -> Result<UnassociatedKeypair, String> {
    check_owner_file(path)?;
    let mut raw =
        std::fs::read(path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let parsed = parse_sealed_key(&raw, path);
    raw.zeroize();
    parsed
}

fn parse_sealed_key(raw: &[u8], path: &Path) -> Result<UnassociatedKeypair, String> {
    if !raw.starts_with(HEADER) || raw.len() <= HEADER.len() + SEAL_KEY_LEN {
        return Err(format!("{} is not a valid I2P key file", path.display()));
    }
    let rest = &raw[HEADER.len()..];
    let mut seal_key = [0u8; SEAL_KEY_LEN];
    seal_key.copy_from_slice(&rest[..SEAL_KEY_LEN]);
    let unsealed = UnassociatedKeypair::unseal(&seal_key, &rest[SEAL_KEY_LEN..])
        .map_err(|error| format!("could not unseal {}: {error}", path.display()));
    seal_key.zeroize();
    unsealed
}

fn create_key(dir: &Path, path: &Path, name: &str) -> Result<UnassociatedKeypair, String> {
    let key = UnassociatedKeypair::generate();
    let mut seal_key = [0u8; SEAL_KEY_LEN];
    getrandom::fill(&mut seal_key).map_err(|error| format!("randomness unavailable: {error}"))?;
    let mut sealed = key
        .seal(&seal_key)
        .map_err(|error| format!("could not seal {}: {error}", path.display()))?;
    let mut raw = Vec::with_capacity(HEADER.len() + SEAL_KEY_LEN + sealed.len());
    raw.extend_from_slice(HEADER);
    raw.extend_from_slice(&seal_key);
    raw.extend_from_slice(&sealed);
    seal_key.zeroize();
    sealed.zeroize();

    let temporary = dir.join(format!("{name}.tmp"));
    let written = write_owner_file(&temporary, path, &raw);
    raw.zeroize();
    written?;
    Ok(key)
}

fn ensure_owner_dir(dir: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true).mode(0o700);
        builder
            .create(dir)
            .map_err(|error| format!("could not create {}: {error}", dir.display()))?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|error| format!("could not restrict {}: {error}", dir.display()))?;
        let mode = std::fs::metadata(dir)
            .map_err(|error| format!("could not stat {}: {error}", dir.display()))?
            .permissions()
            .mode();
        if mode & 0o077 != 0 {
            return Err(format!("{} is readable by other local accounts", dir.display()));
        }
    }
    #[cfg(windows)]
    {
        std::fs::create_dir_all(dir)
            .map_err(|error| format!("could not create {}: {error}", dir.display()))?;
        restrict_windows_acl(dir, true)?;
    }
    #[cfg(not(any(unix, windows)))]
    {
        std::fs::create_dir_all(dir)
            .map_err(|error| format!("could not create {}: {error}", dir.display()))?;
    }
    Ok(())
}

fn check_owner_file(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path)
            .map_err(|error| format!("could not stat {}: {error}", path.display()))?
            .permissions()
            .mode();
        if mode & 0o077 != 0 {
            return Err(format!(
                "{} is accessible to accounts other than its owner",
                path.display()
            ));
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
    Ok(())
}

fn write_owner_file(temporary: &Path, target: &Path, bytes: &[u8]) -> Result<(), String> {
    let refused = |error: std::io::Error| format!("could not write {}: {error}", target.display());
    #[cfg(unix)]
    let mut file = {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let file = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(temporary)
            .map_err(refused)?;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))
            .map_err(refused)?;
        file
    };
    #[cfg(not(unix))]
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(temporary)
        .map_err(refused)?;

    file.write_all(bytes).map_err(refused)?;
    file.sync_all().map_err(refused)?;
    drop(file);
    #[cfg(windows)]
    restrict_windows_acl(temporary, false)?;
    std::fs::rename(temporary, target).map_err(refused)
}

#[cfg(windows)]
fn restrict_windows_acl(path: &Path, directory: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let sid = custody_wire::place::own_account()?
        .windows_sids
        .into_iter()
        .next()
        .ok_or_else(|| "the current Windows account SID is unavailable".to_string())?;
    let grant = if directory {
        format!("*{sid}:(OI)(CI)F")
    } else {
        format!("*{sid}:F")
    };
    let output = std::process::Command::new("icacls.exe")
        .arg(path)
        .args(["/inheritance:r", "/grant:r", &grant, "/Q"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| format!("could not restrict {}: {error}", path.display()))?;
    if !output.status.success() {
        return Err(format!(
            "could not set owner-only permissions on {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use personae::{IdentityProvider, InMemoryProvider};

    use super::*;

    #[test]
    fn receiving_and_web_keys_persist_separately_and_link_to_no_persona() {
        let dir = tempfile::tempdir().unwrap();
        let persona = InMemoryProvider::from_seed([41; 32]);
        let receiving = load_or_create_key(dir.path(), RECEIVING_KEY_FILE).unwrap();
        let web = load_or_create_key(dir.path(), WEB_KEY_FILE).unwrap();
        assert_ne!(receiving.public_key().to_bytes(), web.public_key().to_bytes());
        for other in [
            persona.master_public_key().to_bytes(),
            persona
                .derived_keypair(b"release-holder")
                .unwrap()
                .public_key()
                .to_bytes(),
        ] {
            assert_ne!(receiving.public_key().to_bytes(), other);
            assert_ne!(web.public_key().to_bytes(), other);
        }

        let reloaded_receiving = load_or_create_key(dir.path(), RECEIVING_KEY_FILE).unwrap();
        let reloaded_web = load_or_create_key(dir.path(), WEB_KEY_FILE).unwrap();
        assert_eq!(
            receiving.public_key().to_bytes(),
            reloaded_receiving.public_key().to_bytes()
        );
        assert_eq!(
            web.public_key().to_bytes(),
            reloaded_web.public_key().to_bytes()
        );
    }
}
