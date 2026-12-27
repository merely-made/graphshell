use std::path::Path;
use std::time::Duration;

use custody_wire::contract::{Operation, Outcome};
use custody_wire::{Client, Secret};
use dramatis_resident::custodian::InstalledCustodian;

const UNLOCK_DEADLINE: Duration = Duration::from_secs(60);

pub fn open_client(installed: &InstalledCustodian) -> Result<Client, String> {
    #[cfg(unix)]
    let connector = custody_wire::transport::UnixSocketConnector::new(&installed.endpoint).with_signed(installed.server.signed.clone());
    #[cfg(windows)]
    let connector = custody_wire::transport::NamedPipeConnector::new(&installed.endpoint);
    Client::open(&connector, &installed.server).map_err(|e| e.to_string())
}

pub fn unlock_direct(passphrase: &[u8], settings: &Path) -> Result<String, String> {
    let session_note = crate::custodian_launch::ensure_started()?;
    let installed = InstalledCustodian::load()?
        .ok_or_else(|| format!("no custodian is set up (expected {}); run `djinn-custodian setup`", dramatis_resident::custodian::installed_path().display()))?;
    let client = open_client(&installed)?;
    let note = match client.call(Operation::Unlock { passphrase: Secret::copy_from(passphrase) }, UNLOCK_DEADLINE) {
        Outcome::Success { .. } => "unlocked the custodian",
        Outcome::Refused { code } if code.ends_with("already-unlocked") => "the custodian was already unlocked",
        other => return Err(format!("the custodian did not unlock ({})", other.code().unwrap_or("no reason given"))),
    };
    let ends = session_note.map(|n| format!("; {n}")).unwrap_or_default();
    Ok(format!("{note}; {}{ends}", crate::ssh_certificate::issue_text(&client, settings)))
}
