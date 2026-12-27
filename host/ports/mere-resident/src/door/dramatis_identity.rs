use std::sync::Arc;
use dramatis_resident::keeper::Keeper;
use dramatis_resident::native::{NativeIdentityAction, NativeIdentityResult};
use personae::IdentityError;
use castellan_client::custody::CustodyCall;
use ostiary::{app_admission::AppId, declaration::AppAuthority};
use site_model::clip::ClipPayloadV1;
use site_model::named::{ContentKey, Lock};
use super::clip_signing::{self, SignedClip};
use super::link_unlocks;
use super::local_session::DoorIdentity;
use super::resident_identity::{CustodyFuture, ResidentIdentity, system_name};

impl DoorIdentity for Keeper {
    fn door_persona(&self) -> Result<[u8; 32], IdentityError> {
        self.opened_persona()
    }
}

impl ResidentIdentity for Keeper {
    fn native_action(&self, action: NativeIdentityAction) -> NativeIdentityResult {
        Keeper::native_action(self, action)
    }

    fn computer_name(&self) -> Option<String> {
        self.host().device_label().or_else(system_name)
    }

    fn unlock_link(&self, lock: &Lock) -> Result<ContentKey, String> {
        link_unlocks::unlock(self.host(), lock)
    }

    fn sign_clip(&self, clip: &ClipPayloadV1, created_ms: u64) -> Result<SignedClip, String> {
        clip_signing::sign(self.host(), clip, created_ms)
    }

    fn custody(
        self: Arc<Self>,
        app: AppId,
        authority: Option<AppAuthority>,
        call: CustodyCall,
    ) -> CustodyFuture {
        self.answer_custody(app, authority, call)
    }
}
