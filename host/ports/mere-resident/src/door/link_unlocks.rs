use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use dramatis_resident::custody_host::{ResidentCustody, ResidentDeviceKeys};
use personae::{DeviceKeyProvider as _, IdentityError, PersonaId};
use site_model::named::{ContentKey, Lock, MAX_LOCK_BYTES, NamedError, READER_LABEL};

use crate::door::browser_carrier::BrowserHostMessage;
use crate::door::resident_identity::ResidentIdentity;

/// Finds the key to one restricted link. This device's own sharing key stays here.
pub fn unlock(custody: &Arc<dyn ResidentCustody>, lock: &Lock) -> Result<ContentKey, String> {
    let wallet = custody.wallet_dir().unwrap_or_default();
    let persona = PersonaId::for_master(&custody.persona_public_key().to_bytes());
    let reader = ResidentDeviceKeys::new(Arc::clone(custody), wallet, custody.device_label())
        .agreement_key(persona, READER_LABEL.as_bytes())
        .map_err(|error| match error {
            IdentityError::Locked => {
                "your vault on this computer is locked. Unlock it, then try again".into()
            },
            other => other.to_string(),
        })?;
    lock.key(&reader.secret()).map_err(|error| match error {
        NamedError::NotForThisReader => "it does not name the profile in use here".into(),
        other => other.to_string(),
    })
}

fn read_lock(text: &str) -> Result<Lock, String> {
    if text.len() > MAX_LOCK_BYTES.div_ceil(3) * 4 {
        return Err("the link's lock is too large".into());
    }
    let bytes = URL_SAFE_NO_PAD
        .decode(text)
        .map_err(|_| "the link's lock cannot be read")?;
    Lock::from_bytes(&bytes).map_err(|error| error.to_string())
}

pub async fn answer<A: ResidentIdentity + ?Sized>(
    personae: Arc<A>,
    id: u64,
    lock: String,
) -> BrowserHostMessage {
    let found = tokio::task::spawn_blocking(move || personae.unlock_link(&read_lock(&lock)?))
        .await
        .unwrap_or_else(|_| Err("this computer could not finish unlocking the link".into()));
    match found {
        Ok(key) => BrowserHostMessage::LinkKey {
            id,
            key: URL_SAFE_NO_PAD.encode(key.as_bytes()),
        },
        Err(problem) => BrowserHostMessage::LinkLocked { id, problem },
    }
}

#[cfg(test)]
mod tests;
