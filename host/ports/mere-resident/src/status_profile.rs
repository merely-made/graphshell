use std::sync::Arc;
use std::time::Duration;

use dramatis::view::{ProfileMismatch, VaultLockView};
use dramatis_resident::custody_host::ResidentCustody;
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::resident_status::ResidentStatusSource;

const RECHECK: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileMismatchV1 {
    pub held: String,
    pub wanted: String,
    pub resolve: String,
}

impl From<ProfileMismatch> for ProfileMismatchV1 {
    fn from(found: ProfileMismatch) -> Self {
        Self {
            held: found.held,
            wanted: found.wanted,
            resolve: "switch the profile (the Dramatis pane's \"Speak as this persona\")".into(),
        }
    }
}

pub fn read_mismatch(host: &dyn ResidentCustody) -> Option<ProfileMismatchV1> {
    host.snapshot().ok().and_then(|s| s.vault.profile_mismatch).map(ProfileMismatchV1::from)
}

pub fn follow(host: &Arc<dyn ResidentCustody>, status: &ResidentStatusSource) -> watch::Receiver<VaultLockView> {
    let mut lock = host.lock_state();
    let initial = *lock.borrow_and_update();
    status.update(|status| status.lock = initial.into());
    let (host, status, mut changes) = (Arc::clone(host), status.clone(), lock.clone());
    tokio::spawn(async move {
        loop {
            let reader = Arc::clone(&host);
            let found = tokio::task::spawn_blocking(move || read_mismatch(reader.as_ref())).await.unwrap_or(None);
            let held = found.is_some();
            status.update(|status| status.profile_mismatch = found);
            let next = if held {
                tokio::select! { next = changes.changed() => Some(next), () = tokio::time::sleep(RECHECK) => None }
            } else {
                Some(changes.changed().await)
            };
            if matches!(next, Some(Err(_))) {
                return;
            }
        }
    });
    lock
}
