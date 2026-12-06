// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The SSH certificate file Djinn writes on each unlock (custody D20): the
//! custodian mints a certificate for the operator's public key, and Djinn
//! writes `<key>-cert.pub` beside it for `CertificateFile`. No agent.
//!
//! Only the `.pub` file is read. Terms: every principal the open persona's
//! face carries and the 12 h maximum, which `ssh-certificate.toml` in
//! Djinn's app directory may narrow (`principals`) and shorten
//! (`valid_minutes`); `key` names another public key.

use std::path::{Path, PathBuf};
use std::time::Duration;

use custody_wire::Client;
use custody_wire::contract::{Answer, Operation, Outcome};
use serde::Deserialize;

use crate::resident_status::ResidentStatusSource;

pub const SETTINGS_FILE: &str = "ssh-certificate.toml";
/// The most the custodian signs.
const MAX_MINUTES: u64 = 12 * 60;
const DEADLINE: Duration = Duration::from_secs(30);

/// Where the settings file lives for an app directory.
pub fn settings_path(app_dir: &Path) -> PathBuf {
    app_dir.join(SETTINGS_FILE)
}

/// What a person may set; absent means the defaults.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CertificateSettings {
    /// The public key to certify; default `~/.ssh/id_ed25519.pub`.
    pub key: Option<PathBuf>,
    /// Ask only for these of the face's principals.
    pub principals: Option<Vec<String>>,
    /// Ask for less than the 12 h maximum.
    pub valid_minutes: Option<u64>,
}

/// The settings file; absent is the defaults, malformed is refused by name.
pub fn load_settings(path: &Path) -> Result<CertificateSettings, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(CertificateSettings::default()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn home() -> Option<PathBuf> {
    // Windows OpenSSH looks under %USERPROFILE%\.ssh.
    let names: [&str; 2] = if cfg!(windows) { ["USERPROFILE", "HOME"] } else { ["HOME", "USERPROFILE"] };
    names.iter().find_map(|name| std::env::var_os(name).filter(|v| !v.is_empty())).map(PathBuf::from)
}

impl CertificateSettings {
    /// The public key file to certify.
    pub fn key_path(&self) -> Result<PathBuf, String> {
        let path = match &self.key {
            Some(path) => match path.strip_prefix("~") {
                Ok(rest) => home().ok_or("no home directory for `~` in the key setting")?.join(rest),
                Err(_) => path.clone(),
            },
            None => home().ok_or("no home directory to find ~/.ssh/id_ed25519.pub")?.join(".ssh").join("id_ed25519.pub"),
        };
        if path.extension().and_then(|e| e.to_str()) != Some("pub") {
            return Err(format!("{} is not a .pub file; only a public key is read", path.display()));
        }
        Ok(path)
    }

    fn valid_secs(&self) -> Result<u64, String> {
        match self.valid_minutes {
            None => Ok(MAX_MINUTES * 60),
            Some(0) => Err("valid_minutes must be above zero".into()),
            Some(minutes) if minutes > MAX_MINUTES => Err(format!("valid_minutes {minutes} is above the {MAX_MINUTES} the custodian signs")),
            Some(minutes) => Ok(minutes * 60),
        }
    }
}

/// `id_ed25519.pub` -> `id_ed25519-cert.pub`, beside it (OpenSSH's naming).
pub fn certificate_path(key: &Path) -> PathBuf {
    let stem = key.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    key.with_file_name(format!("{stem}-cert.pub"))
}

/// The principals line of the face command's text.
fn face_principals(text: &str) -> Vec<String> {
    text.lines()
        .find_map(|line| line.trim().strip_prefix("principals:"))
        .map(|list| list.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect())
        .unwrap_or_default()
}

fn narrowed(face: Vec<String>, wanted: Option<&[String]>) -> Vec<String> {
    match wanted {
        Some(wanted) => face.into_iter().filter(|p| wanted.contains(p)).collect(),
        None => face,
    }
}

fn read_public_key(path: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let line = text.lines().next().unwrap_or("").trim();
    if !line.starts_with("ssh-") && !line.starts_with("ecdsa-") && !line.starts_with("sk-") {
        return Err(format!("{} does not hold an OpenSSH public key", path.display()));
    }
    Ok(line.to_string())
}

fn call(client: &Client, operation: Operation) -> Result<Answer, String> {
    match client.call(operation, DEADLINE) {
        Outcome::Success { answer } => Ok(answer),
        other => Err(other.code().unwrap_or("no reason given").to_string()),
    }
}

/// What a mint wrote.
#[derive(Debug, PartialEq, Eq)]
pub struct Issued {
    pub path: PathBuf,
    pub principals: Vec<String>,
    pub valid_minutes: u64,
}

/// Mint for the settings' key under the open persona's face and write the
/// certificate file.
pub fn issue(client: &Client, settings: &CertificateSettings) -> Result<Issued, String> {
    let key = settings.key_path()?;
    if !key.is_file() {
        return Err(format!("no public key at {} (set `key` in {SETTINGS_FILE})", key.display()));
    }
    let public_key = read_public_key(&key)?;
    let valid_for_secs = settings.valid_secs()?;
    let Answer::Snapshot { snapshot } = call(client, Operation::Snapshot {})? else {
        return Err("the custodian's snapshot did not check".into());
    };
    let profile = snapshot.profiles.iter().find(|p| p.selected).map(|p| p.id.clone()).ok_or("the custodian holds no open persona")?;
    let Answer::VaultOutput { text } = call(client, Operation::VaultCommand { profile, command: "face".into(), args: Vec::new() })? else {
        return Err("the custodian's face answer did not check".into());
    };
    let principals = narrowed(face_principals(&text), settings.principals.as_deref());
    if principals.is_empty() {
        return Err("the open persona's face carries no principal the settings allow".into());
    }
    let minted = Operation::MintSshCertificate { profile: None, public_key, principals: principals.clone(), valid_for_secs };
    let Answer::SshCertificate { certificate } = call(client, minted)? else {
        return Err("the custodian's certificate did not check".into());
    };
    let path = certificate_path(&key);
    write_certificate(&path, &certificate)?;
    Ok(Issued { path, principals, valid_minutes: valid_for_secs / 60 })
}

fn write_certificate(path: &Path, certificate: &str) -> Result<(), String> {
    let temp = path.with_extension("pub.tmp");
    let text = format!("{}\n", certificate.trim_end());
    std::fs::write(&temp, text).map_err(|e| format!("{}: {e}", temp.display()))?;
    std::fs::rename(&temp, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// [`issue`] as one line of words, for the terminal and the status.
pub fn issue_text(client: &Client, settings_file: &Path) -> String {
    let outcome = load_settings(settings_file).and_then(|settings| issue(client, &settings));
    match outcome {
        Ok(done) => format!("wrote {} ({}; {} min)", done.path.display(), done.principals.join(", "), done.valid_minutes),
        Err(why) => format!("no certificate written: {why}"),
    }
}

/// What the status says when a profile mismatch keeps identity pending: no
/// mint (the raw wire client would bypass Dramatis's guard).
fn pending_text(mismatch: &crate::status_profile::ProfileMismatchV1) -> String {
    format!("no certificate written: identity is pending (vault holds {}, wanted {})", mismatch.held, mismatch.wanted)
}

/// A written line, once the vault locks: it no longer reads as current.
pub fn locked_text(text: &str) -> String {
    match text.strip_prefix("wrote ") {
        Some(rest) => format!("last wrote {rest} (vault locked since)"),
        None => text.to_string(),
    }
}

/// The lock: mark what the status says about the certificate as past.
pub fn on_lock(status: &ResidentStatusSource) {
    status.update(|status| status.ssh_certificate = status.ssh_certificate.as_deref().map(locked_text));
}

/// An unlock the resident observed: mint on a thread and put the result in
/// the status, unless a profile mismatch keeps identity pending. The
/// resident's own session is the principal the unlock consented for. Must
/// run inside the tokio runtime.
pub fn on_unlock(status: &ResidentStatusSource, host: &std::sync::Arc<dyn dramatis_resident::custody_host::ResidentCustody>, app_dir: PathBuf) {
    let (status, host) = (status.clone(), std::sync::Arc::clone(host));
    tokio::task::spawn_blocking(move || {
        let text = if let Some(mismatch) = crate::status_profile::read_mismatch(host.as_ref()) {
            pending_text(&mismatch)
        } else { match dramatis_resident::custodian::InstalledCustodian::load() {
            Ok(Some(installed)) => match crate::custodian_unlock::open_client(&installed) {
                Ok(client) => issue_text(&client, &settings_path(&app_dir)),
                Err(why) => format!("no certificate written: {why}"),
            },
            Ok(None) => "no certificate written: no custodian is set up".into(),
            Err(why) => format!("no certificate written: {why}"),
        } };
        status.update(|status| status.ssh_certificate = Some(text));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_certificate_goes_beside_the_key_under_openssh_naming() {
        assert_eq!(certificate_path(Path::new("/h/.ssh/id_ed25519.pub")), Path::new("/h/.ssh/id_ed25519-cert.pub"));
    }

    #[test]
    fn only_a_pub_file_is_a_key_setting() {
        let settings = CertificateSettings { key: Some("/h/.ssh/id_ed25519".into()), ..Default::default() };
        assert!(settings.key_path().unwrap_err().contains("only a public key"));
        let settings = CertificateSettings { key: Some("/h/k/work.pub".into()), ..Default::default() };
        assert_eq!(settings.key_path().unwrap(), Path::new("/h/k/work.pub"));
    }

    #[test]
    fn the_face_text_gives_its_principals_and_settings_only_narrow_them() {
        let text = "face: \"work\"\n  principals: alice, ops\n  actions:    login\n";
        let face = face_principals(text);
        assert_eq!(face, ["alice", "ops"]);
        assert_eq!(narrowed(face.clone(), Some(&["ops".to_string(), "root".to_string()])), ["ops"]);
        assert_eq!(narrowed(face, None), ["alice", "ops"]);
    }

    #[test]
    fn validity_defaults_to_the_maximum_and_only_shortens() {
        let at = |minutes| CertificateSettings { valid_minutes: minutes, ..Default::default() }.valid_secs();
        assert_eq!(at(None).unwrap(), 12 * 3600);
        assert_eq!(at(Some(30)).unwrap(), 1800);
        assert_eq!(at(Some(720)).unwrap(), 12 * 3600);
        assert!(at(Some(721)).unwrap_err().contains("above the 720"));
        assert!(at(Some(0)).is_err());
    }

    #[test]
    fn a_mismatch_leaves_identity_pending_in_words() {
        let found = crate::status_profile::ProfileMismatchV1 { held: "a".into(), wanted: "b".into(), resolve: String::new() };
        let text = pending_text(&found);
        assert!(text.starts_with("no certificate written") && text.contains("vault holds a, wanted b"), "{text}");
    }

    #[test]
    fn a_written_line_reads_as_past_once_locked() {
        let once = locked_text("wrote /h/id-cert.pub (ops; 30 min)");
        assert_eq!(once, "last wrote /h/id-cert.pub (ops; 30 min) (vault locked since)");
        assert_eq!(locked_text(&once), once);
        assert_eq!(locked_text("no certificate written: x"), "no certificate written: x");
    }

    #[test]
    fn settings_absent_are_defaults_and_unknown_keys_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = settings_path(dir.path());
        assert_eq!(load_settings(&file).unwrap(), CertificateSettings::default());
        std::fs::write(&file, "valid_minutes = 60\nprincipals = [\"ops\"]\n").unwrap();
        assert_eq!(load_settings(&file).unwrap().valid_minutes, Some(60));
        std::fs::write(&file, "valid_hours = 1\n").unwrap();
        assert!(load_settings(&file).is_err());
    }

    #[test]
    fn a_private_key_is_never_taken_for_a_public_one() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("id.pub");
        std::fs::write(&file, "-----BEGIN OPENSSH PRIVATE KEY-----\n").unwrap();
        assert!(read_public_key(&file).is_err());
        std::fs::write(&file, "ssh-ed25519 AAAA comment\n").unwrap();
        assert_eq!(read_public_key(&file).unwrap(), "ssh-ed25519 AAAA comment");
    }

    #[test]
    fn the_file_is_written_whole_with_a_newline_and_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("k-cert.pub");
        write_certificate(&path, "ssh-ed25519-cert-v01@openssh.com AAAA").unwrap();
        write_certificate(&path, "ssh-ed25519-cert-v01@openssh.com BBBB").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "ssh-ed25519-cert-v01@openssh.com BBBB\n");
    }
}
