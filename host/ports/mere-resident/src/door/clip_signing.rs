use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use castellan_client::custody::CustodyRefusal;
use dramatis_resident::custody_host::ResidentCustody;
use site_model::clip::{ClipPayloadV1, clip_address, clip_body};
use site_model::clip_file::{open_clip_file, pack_clip};
use site_model::editions::{EditionLimits, EditionWriter, verify_edition_chain};
use stickleback::{SigningRefusal, WriterKey};

use crate::door::browser_carrier::BrowserHostMessage;
use crate::door::resident_identity::ResidentIdentity;

const OWNER: &str = "org.mere.graphshell/browser-clips";
const MADE_WITH: &str = "turnstone companion";
const MAX_PAYLOAD_BYTES: usize = 512 * 1024;

pub struct SignedClip {
    pub address: String,
    pub file: Vec<u8>,
}

struct ClipKey {
    custody: Arc<dyn ResidentCustody>,
    public: [u8; 32],
}

impl WriterKey for ClipKey {
    fn public_key(&self) -> [u8; 32] {
        self.public
    }

    fn sign(&self, bytes: &[u8]) -> Result<[u8; 64], SigningRefusal> {
        self.custody
            .unassociated_sign(OWNER, self.public, bytes)
            .map_err(|refusal| SigningRefusal::Refused(in_words(refusal)))
    }
}

fn in_words(refusal: CustodyRefusal) -> String {
    match refusal {
        CustodyRefusal::Locked => {
            "your vault on this computer is locked. Unlock it, then try again".into()
        },
        other => other.to_string(),
    }
}

fn sign_with(
    key: Box<dyn WriterKey>,
    clip: &ClipPayloadV1,
    created_ms: u64,
) -> Result<SignedClip, String> {
    let publisher = key.public_key();
    let payload = clip.encode().map_err(|error| error.to_string())?;
    let body = clip_body(clip, MADE_WITH, created_ms).map_err(|error| error.to_string())?;
    let operation = EditionWriter::elsewhere(key)
        .append(&body)
        .map_err(|error| error.to_string())?;
    let operations = [operation];
    let chain = verify_edition_chain(&publisher, &operations, EditionLimits::default())
        .map_err(|error| error.to_string())?;
    let address = clip_address(publisher, chain.head().id);
    let file = pack_clip(&operations, &payload).map_err(|error| error.to_string())?;
    open_clip_file(&address, &file, None).map_err(|error| error.to_string())?;
    Ok(SignedClip {
        address: address.to_string(),
        file,
    })
}

/// Signs one clip with a new key that is tied to no profile. The key stays here.
pub fn sign(
    custody: &Arc<dyn ResidentCustody>,
    clip: &ClipPayloadV1,
    created_ms: u64,
) -> Result<SignedClip, String> {
    if clip.encode().map_err(|error| error.to_string())?.len() > MAX_PAYLOAD_BYTES {
        return Err("the clip is too long to sign here".into());
    }
    if custody.is_locked() {
        return Err(in_words(CustodyRefusal::Locked));
    }
    let public = custody.unassociated_key(OWNER).map_err(in_words)?;
    let custody = Arc::clone(custody);
    sign_with(Box::new(ClipKey { custody, public }), clip, created_ms)
}

pub async fn answer<A: ResidentIdentity + ?Sized>(
    personae: Arc<A>,
    id: u64,
    clip: ClipPayloadV1,
    created_ms: u64,
) -> BrowserHostMessage {
    let signed = tokio::task::spawn_blocking(move || personae.sign_clip(&clip, created_ms))
        .await
        .unwrap_or_else(|_| Err("this computer could not finish signing the clip".into()));
    match signed {
        Ok(SignedClip { address, file }) => BrowserHostMessage::SignedClip {
            id,
            address,
            file: URL_SAFE_NO_PAD.encode(file),
        },
        Err(problem) => BrowserHostMessage::ClipUnsigned { id, problem },
    }
}

#[cfg(test)]
mod tests;
