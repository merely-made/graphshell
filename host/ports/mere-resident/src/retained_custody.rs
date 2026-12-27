use std::path::PathBuf;
use std::sync::Arc;

use castellan_client::custody::CustodyRefusal;
use castellan_client::custody_payload::{PayloadBytes, PayloadOperation, PayloadRequest, PayloadResult};
use dramatis_resident::custody_host::ResidentCustody;
use eidetic::{Hash, PayloadSealer, SealedBlobRef};
use pandect::{RetainedCustody, SharedSealer};
use personae::{PersonaId, ProfileId};

pub const RETAINED_LANE: &str = "mere.retained-page-text/shared-v1";

const NO_KEY: &str = "The vault is unlocked, but no sealing key is staged for retained page text (no wallet or key epoch for this persona).";
const LOCKED: &str = "The vault is locked; page text is not being kept or read.";

#[derive(Clone)]
pub struct RetainedSealing {
    pub(crate) sealer: SharedSealer,
    pub(crate) vault: Option<(uuid::Uuid, SharedSealer)>,
    pub(crate) gate: Arc<dyn RetainedCustody>,
}

impl RetainedSealing {
    pub fn unconfigured() -> Self {
        Self {
            vault: None,
            sealer: Arc::new(Refusing),
            gate: Arc::new(Refusing),
        }
    }

    pub fn custodial(
        host: Arc<dyn ResidentCustody>,
        wallet_root: PathBuf,
        persona: PersonaId,
        profile: ProfileId,
    ) -> Self {
        Self::in_lane(host, wallet_root, persona, profile, RETAINED_LANE.to_owned(), None, false)
    }

    pub(crate) fn in_lane(
        host: Arc<dyn ResidentCustody>,
        wallet_root: PathBuf,
        persona: PersonaId,
        profile: ProfileId,
        lane: String,
        bound_master: Option<[u8; 32]>,
        travels: bool,
    ) -> Self {
        let custody = Arc::new(CustodialRetained {
            lane,
            travels,
            bound_master,
            host,
            wallet_root,
            persona,
            profile,
        });
        Self {
            vault: None,
            sealer: custody.clone(),
            gate: custody,
        }
    }

    pub fn with(sealer: SharedSealer, gate: Arc<dyn RetainedCustody>) -> Self {
        Self {
            sealer,
            gate,
            vault: None,
        }
    }
}

struct Refusing;

impl RetainedCustody for Refusing {
    fn writable(&self) -> Result<(), String> {
        Err("Page text cannot be kept: no wallet custody is configured for this resident.".into())
    }
}

impl PayloadSealer for Refusing {
    fn seal(&self, _: &Hash, _: &[u8]) -> eidetic::Result<(Vec<u8>, SealedBlobRef)> {
        Err(eidetic::Error::new("retained page text has no custody configured"))
    }
    fn unseal(&self, _: &Hash, _: &SealedBlobRef, _: &[u8]) -> eidetic::Result<Vec<u8>> {
        Err(eidetic::Error::new("retained page text has no custody configured"))
    }
}

pub struct CustodialRetained {
    lane: String,
    travels: bool,
    bound_master: Option<[u8; 32]>,
    host: Arc<dyn ResidentCustody>,
    wallet_root: PathBuf,
    persona: PersonaId,
    profile: ProfileId,
}

impl CustodialRetained {
    fn call(
        &self,
        hash: &Hash,
        operation: PayloadOperation,
        travels: bool,
    ) -> eidetic::Result<PayloadResult> {
        self.writable().map_err(eidetic::Error::new)?;
        let master = self.bound_master.unwrap_or_else(|| self.host.master_public_key().to_bytes());
        // Every machine of a person names this key alike. The main key differs between them once
        // the persona has recovery words, and a recovery replaces it.
        let person = self.host.persona_public_key().to_bytes();
        let scope = if travels {
            serde_json::to_vec(&(&self.lane, &person))
        } else {
            serde_json::to_vec(&(&self.lane, &self.profile.0, &master))
        }
        .map_err(|error| eidetic::Error::new(error.to_string()))?;
        let request = PayloadRequest {
            profile: self.profile.clone(),
            master,
            content_hash: *hash,
            operation,
            custody_epoch: self.host.custody_epoch().map_err(|e| eidetic::Error::new(e.to_string()))?,
        };
        request
            .validate()
            .map_err(|reason| eidetic::Error::new(reason))?;
        self.host
            .payload(&self.wallet_root, self.persona, request, scope)
            .map_err(|refusal| match refusal {
                CustodyRefusal::Locked if self.bound_master.is_some() => {
                    eidetic::Error::new(if self.host.is_locked() {
                        "the persona vault is locked"
                    } else {
                        "the persona wallet has no released sealing key"
                    })
                },
                CustodyRefusal::Locked if self.host.is_locked() => eidetic::Error::new(LOCKED),
                CustodyRefusal::Locked => eidetic::Error::new(NO_KEY),
                other => eidetic::Error::new(format!("retained-content custody: {other}")),
            })
    }
}

impl RetainedCustody for CustodialRetained {
    fn writable(&self) -> Result<(), String> {
        if self.host.is_locked() {
            Err(if self.bound_master.is_some() { "the persona vault is locked" } else { LOCKED }.into())
        } else if self.bound_master.is_some_and(|master| {
            self.host.master_public_key().to_bytes() != master || self.host.current_profile_id() != self.profile
        }) {
            Err("the reservoir belongs to a different custody identity".into())
        } else {
            Ok(())
        }
    }
}

impl PayloadSealer for CustodialRetained {
    fn seal(&self, hash: &Hash, cleartext: &[u8]) -> eidetic::Result<(Vec<u8>, SealedBlobRef)> {
        match self.call(
            hash,
            PayloadOperation::Seal {
                bytes: PayloadBytes(cleartext.to_vec()),
            },
            self.travels,
        )? {
            PayloadResult::Sealed { bytes, marker } => Ok((bytes.0, marker)),
            PayloadResult::Clear { .. } => Err(eidetic::Error::new("custody did not seal")),
        }
    }

    fn unseal(
        &self,
        hash: &Hash,
        marker: &SealedBlobRef,
        sealed: &[u8],
    ) -> eidetic::Result<Vec<u8>> {
        let open = |travels| {
            let operation = PayloadOperation::Unseal {
                bytes: PayloadBytes(sealed.to_vec()),
                marker: marker.clone(),
            };
            self.call(hash, operation, travels)
        };
        let opened = match open(self.travels) {
            Err(reason) if self.travels => open(false).map_err(|_| reason),
            opened => opened,
        };
        match opened? {
            PayloadResult::Clear { bytes } if Hash::of(&bytes.0) == *hash => Ok(bytes.0),
            _ => Err(eidetic::Error::new("custody returned invalid retained bytes")),
        }
    }
}
