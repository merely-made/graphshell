//! A per-exchange snapshot. Recheck the pin on disk under a short lock
//! before publishing first contact or an explicitly approved replacement.
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use super::{Change, Failure};

type Fingerprint = [u8; 32];
type Entries = BTreeMap<String, Fingerprint>;

pub(super) struct Pins {
    file: PathBuf,
    before: Entries,
    approved: Option<Change>,
    error: OnceLock<Failure>,
}

impl Pins {
    pub(super) fn open(file: &Path, approved: Option<&Change>) -> Result<Self, Failure> {
        Ok(Self {
            file: file.to_owned(),
            before: read(file)?,
            approved: approved.cloned(),
            error: OnceLock::new(),
        })
    }

    pub(super) fn failure(&self, error: errand::Error) -> Failure {
        if let Some(reason) = self.error.get() {
            return reason.clone();
        }
        match error {
            errand::Error::CertificateChanged { host, pinned, seen } => Failure::Changed(Change {
                target: host,
                pinned,
                seen,
            }),
            errand::Error::BadUrl(message) => Failure::BadAddress(message),
            errand::Error::Timeout => Failure::Timeout,
            errand::Error::UnsupportedScheme(_) => Failure::MissingTransport,
            error => Failure::Exchange(error.to_string()),
        }
    }

    fn record(&self, target: &str, seen: Fingerprint) -> Result<(), Failure> {
        let parent = self
            .file
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent).map_err(storage)?;
        let mut lock_name = self.file.as_os_str().to_owned();
        lock_name.push(".lock");
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(lock_name)
            .map_err(storage)?;
        lock.try_lock().map_err(storage)?;

        let mut entries = read(&self.file)?;
        match entries.get(target) {
            Some(pinned) if pinned == &seen => return Ok(()),
            Some(pinned) => {
                let change = Change {
                    target: target.to_owned(),
                    pinned: hex(pinned),
                    seen: hex(&seen),
                };
                if self.approved.as_ref() != Some(&change) {
                    return Err(Failure::Changed(change));
                }
            },
            None if self.before.contains_key(target)
                || self
                    .approved
                    .as_ref()
                    .is_some_and(|change| change.target == target) =>
            {
                return Err(Failure::Trust(
                    "The previous certificate pin is missing".into(),
                ));
            },
            None => (),
        }
        entries.insert(target.to_owned(), seen);
        let mut temp = tempfile::NamedTempFile::new_in(parent).map_err(storage)?;
        for (name, fingerprint) in entries {
            writeln!(temp, "{} {name}", hex(&fingerprint)).map_err(storage)?;
        }
        temp.as_file().sync_all().map_err(storage)?;
        temp.persist(&self.file).map_err(storage)?;
        Ok(())
    }
}

impl errand::TofuStore for Pins {
    fn fingerprint(&self, target: &str) -> Option<Fingerprint> {
        let pin = self.before.get(target)?;
        if self
            .approved
            .as_ref()
            .is_some_and(|change| change.target == target && change.pinned == hex(pin))
        {
            // Have Errand invoke try_pin with the authenticated leaf before
            // writing the request. Only record() can authorize the change.
            return None;
        }
        Some(*pin)
    }

    fn pin(&self, target: &str, fingerprint: Fingerprint) {
        let _ = self.try_pin(target, fingerprint);
    }

    fn try_pin(&self, target: &str, fingerprint: Fingerprint) -> Result<(), String> {
        self.record(target, fingerprint).map_err(|error| {
            let message = error.to_string();
            let _ = self.error.set(error);
            message
        })
    }
}

fn storage(error: impl std::fmt::Display) -> Failure {
    Failure::Trust(error.to_string())
}

fn hex(pin: &Fingerprint) -> String {
    pin.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn read(file: &Path) -> Result<Entries, Failure> {
    let raw = match fs::read_to_string(file) {
        Ok(raw) => raw,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Entries::new()),
        Err(error) => return Err(storage(error)),
    };
    let invalid = || Failure::Trust("Invalid Gemini pin file".into());
    if !raw.ends_with('\n') {
        return Err(invalid());
    }
    let mut entries = Entries::new();
    for line in raw.lines() {
        let (value, name) = line.split_once(' ').ok_or_else(invalid)?;
        if value.len() != 64
            || !value.is_ascii()
            || name.is_empty()
            || name.contains(char::is_whitespace)
        {
            return Err(invalid());
        }
        let mut pin = [0; 32];
        for (index, byte) in pin.iter_mut().enumerate() {
            *byte =
                u8::from_str_radix(&value[index * 2..index * 2 + 2], 16).map_err(|_| invalid())?;
        }
        if entries.insert(name.to_owned(), pin).is_some() {
            return Err(invalid());
        }
    }
    Ok(entries)
}
