use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use site_model::address::KnotAddress;
use site_model::clip_file::{MAX_CLIP_FILE_BYTES, open_clip_file, pack_clip};
use site_model::editions::EditionLimits;
use stickleback::edition::{EditionChain, merge_evidence};

use crate::door::browser_carrier::BrowserHostMessage;
use crate::resident_holder::HeldHere;

const ALONE: &str = "this computer is not set up to share with your others";

/// Clips kept on the owner's own computers. These calls block, so they run off the
/// async threads.
pub trait ClipShelf: Send + Sync {
    /// Names the computers that took the clip.
    fn keep(&self, chain: EditionChain, content: Vec<u8>) -> Result<Vec<String>, String>;
    fn read(&self, address: &KnotAddress) -> Result<(EditionChain, Vec<u8>), String>;
    /// Adds what this computer itself holds.
    fn also_here(&self, here: HeldHere);
}

fn check(address: &str, file: &str) -> Result<(EditionChain, Vec<u8>), String> {
    let address = KnotAddress::parse(address).map_err(|error| error.to_string())?;
    if file.len() > MAX_CLIP_FILE_BYTES.div_ceil(3) * 4 {
        return Err("the clip's file is too large".into());
    }
    let file = URL_SAFE_NO_PAD
        .decode(file)
        .map_err(|_| "the clip's file cannot be read")?;
    let clip = open_clip_file(&address, &file, None).map_err(|error| error.to_string())?;
    let limits = EditionLimits::default();
    let chain = merge_evidence(&clip.frame.key, None, &clip.evidence, limits)
        .map_err(|error| error.to_string())?;
    let content = clip.frame.payload.encode();
    Ok((chain, content.map_err(|error| error.to_string())?))
}

pub async fn keep(
    shelf: Option<Arc<dyn ClipShelf>>,
    id: u64,
    address: String,
    file: String,
) -> BrowserHostMessage {
    let kept = tokio::task::spawn_blocking(move || {
        let shelf = shelf.ok_or(ALONE)?;
        let (chain, content) = check(&address, &file)?;
        shelf.keep(chain, content)
    })
    .await
    .unwrap_or_else(|_| Err("this computer could not finish sending the clip".into()));
    match kept {
        Ok(devices) => BrowserHostMessage::ClipKept { id, devices },
        Err(problem) => BrowserHostMessage::ClipNotKept { id, problem },
    }
}

fn fetch(shelf: Option<Arc<dyn ClipShelf>>, text: &str) -> Result<Vec<u8>, String> {
    let shelf = shelf.ok_or(ALONE)?;
    let address = KnotAddress::parse(text).map_err(|error| error.to_string())?;
    let (chain, content) = shelf.read(&address)?;
    let file = pack_clip(chain.operations(), &content).map_err(|error| error.to_string())?;
    open_clip_file(&address, &file, None).map_err(|error| error.to_string())?;
    Ok(file)
}

pub async fn read(
    shelf: Option<Arc<dyn ClipShelf>>,
    id: u64,
    address: String,
) -> BrowserHostMessage {
    let asked = address.clone();
    let found = tokio::task::spawn_blocking(move || fetch(shelf, &asked))
        .await
        .unwrap_or_else(|_| Err("this computer could not finish looking for the clip".into()));
    match found {
        Ok(file) => BrowserHostMessage::KeptClip {
            id,
            address,
            file: URL_SAFE_NO_PAD.encode(file),
        },
        Err(problem) => BrowserHostMessage::ClipNotFound { id, problem },
    }
}

#[cfg(test)]
mod tests;
