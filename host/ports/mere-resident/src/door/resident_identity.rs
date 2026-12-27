use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use dramatis_resident::native::{NativeIdentityAction, NativeIdentityFailure, NativeIdentityResult};
use dramatis_resident::identity::IdentityAuthority;
use crate::door::local_session::DoorIdentity;
use ostiary::app_admission::AppId;
use site_model::clip::ClipPayloadV1;
use site_model::named::{ContentKey, Lock};
use super::clip_signing::SignedClip;
use castellan_client::custody::{CustodyAnswer, CustodyCall, CustodyRefusal};
use ostiary::declaration::AppAuthority;

pub type CustodyFuture =
    Pin<Box<dyn Future<Output = Result<CustodyAnswer, CustodyRefusal>> + Send + 'static>>;

pub trait ResidentIdentity: DoorIdentity + IdentityAuthority + Send + Sync + 'static {
    fn native_action(&self, action: NativeIdentityAction) -> NativeIdentityResult {
        let _ = action;
        NativeIdentityResult::Rejected {
            reason: NativeIdentityFailure::UiUnavailable,
        }
    }

    /// What the person calls this computer, or else its own name for itself.
    fn computer_name(&self) -> Option<String> {
        system_name()
    }

    fn unlock_link(&self, lock: &Lock) -> Result<ContentKey, String> {
        let _ = lock;
        Err("this computer holds no key for links made for you".into())
    }

    fn sign_clip(&self, clip: &ClipPayloadV1, created_ms: u64) -> Result<SignedClip, String> {
        let _ = (clip, created_ms);
        Err("this computer holds no key to sign clips with".into())
    }

    fn custody(
        self: Arc<Self>,
        app: AppId,
        authority: Option<AppAuthority>,
        call: CustodyCall,
    ) -> CustodyFuture {
        let _ = (app, authority, call);
        Box::pin(async { Err(CustodyRefusal::NotServed) })
    }
}

pub(crate) fn system_name() -> Option<String> {
    std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
}

#[cfg(test)]
pub(crate) mod test_support {

    use std::sync::{Arc, Mutex};

    use personae::{IdentityError, InMemoryProvider};

    use super::*;
    use dramatis::view::{
        CarryView, IdentitySurfaceSnapshot, VaultLockView, VaultProtectionView, VaultView,
    };

    pub(crate) struct FixedIdentity {
        provider: InMemoryProvider,
        snapshot: IdentitySurfaceSnapshot,
        pub(crate) intents: Mutex<Vec<String>>,
    }

    impl FixedIdentity {
        pub(crate) fn new(seed: u8) -> Arc<Self> {
            Arc::new(Self {
                provider: InMemoryProvider::from_seed([seed; 32]),
                snapshot: fixed_snapshot(),
                intents: Mutex::new(Vec::new()),
            })
        }
    }

    pub(crate) fn fixed_snapshot() -> IdentitySurfaceSnapshot {
        IdentitySurfaceSnapshot {
            vault: VaultView {
                protection: VaultProtectionView::Ephemeral,
                lock: VaultLockView::Unlocked,
                profile_mismatch: None,
            },
            profiles: Vec::new(),
            carry: CarryView::default(),
        }
    }

    impl DoorIdentity for FixedIdentity {
        fn door_persona(&self) -> Result<[u8; 32], IdentityError> {
            self.provider.door_persona()
        }
    }

    impl ResidentIdentity for FixedIdentity {
        fn computer_name(&self) -> Option<String> {
            Some("study".into())
        }
    }

    impl IdentityAuthority for FixedIdentity {
        fn snapshot(&self) -> std::io::Result<IdentitySurfaceSnapshot> {
            Ok(self.snapshot.clone())
        }

        fn apply_intent(&self, intent: &str, payload: &[u8]) -> Result<(), String> {
            #[derive(serde::Deserialize)]
            struct Confirmation {
                confirmed: Option<bool>,
            }
            let unconfirmed = chirograph::wire::decode::<Confirmation>(payload)
                .ok()
                .and_then(|payload| payload.confirmed)
                == Some(false);
            if unconfirmed {
                return Err("the action must be confirmed".to_string());
            }
            self.intents.lock().unwrap().push(intent.to_string());
            Ok(())
        }
    }
}
