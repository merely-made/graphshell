use std::net::SocketAddr;
use std::sync::{Arc, OnceLock};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use page_load::wire::{ReadRequest, WireLimits};
use smolweb_gateway::read::{ReadPolicy, read_encoded};
use smolweb_gateway::trust::BoundedTrust;
use tokio::io::AsyncWrite;
use tokio::sync::Semaphore;

use crate::door::browser_carrier::{
    BrowserCarrierError, BrowserHostMessage, write_native_message_async,
};

const PART_BYTES: usize = 512 * 1024;
const READS_AT_ONCE: usize = 8;
const REMEMBERED_SITES: usize = 4096;

/// Reads public pages for the browser on this device, as a gateway would.
pub struct PageReads {
    policy: ReadPolicy,
    trust: Arc<dyn gemini_protocol::TofuStore>,
    places: Semaphore,
}

impl PageReads {
    #[must_use]
    pub fn new(policy: ReadPolicy) -> Self {
        let trust: Arc<dyn gemini_protocol::TofuStore> =
            Arc::new(BoundedTrust::new(REMEMBERED_SITES));
        gemini_protocol::set_trust_store(trust.clone());
        Self {
            policy,
            trust,
            places: Semaphore::new(READS_AT_ONCE),
        }
    }

    pub(crate) async fn read(&self, request: &ReadRequest) -> Result<Vec<u8>, String> {
        let _place = self
            .places
            .try_acquire()
            .map_err(|_| "this device is already reading other pages".to_string())?;
        let request = ReadRequest::decode(&request.encode()).map_err(|error| error.to_string())?;
        read_encoded(&request, &self.policy, &self.trust, &WireLimits::default())
            .await
            .map_err(|error| error.to_string())
    }
}

static READS: OnceLock<PageReads> = OnceLock::new();

/// Says where Micron pages come from. Only a call before the first read counts.
pub fn use_reticulum(reticulum: Option<SocketAddr>) {
    READS.get_or_init(|| {
        PageReads::new(ReadPolicy {
            reticulum,
            ..ReadPolicy::default()
        })
    });
}

pub fn on_this_device() -> &'static PageReads {
    READS.get_or_init(|| PageReads::new(ReadPolicy::default()))
}

pub async fn answer<W: AsyncWrite + Unpin>(
    reads: &PageReads,
    writer: &mut W,
    id: u64,
    request: &ReadRequest,
) -> Result<(), BrowserCarrierError> {
    let bytes = match reads.read(request).await {
        Ok(bytes) => bytes,
        Err(problem) => {
            return write_native_message_async(
                writer,
                &BrowserHostMessage::PageUnread { id, problem },
            )
            .await;
        },
    };
    write_parts(writer, id, &bytes).await
}

/// Sends an answer in parts that fit a browser's limit for one message.
pub async fn write_parts<W: AsyncWrite + Unpin>(
    writer: &mut W,
    id: u64,
    bytes: &[u8],
) -> Result<(), BrowserCarrierError> {
    let last = bytes.len().div_ceil(PART_BYTES).saturating_sub(1);
    for (index, part) in bytes.chunks(PART_BYTES).enumerate() {
        write_native_message_async(
            writer,
            &BrowserHostMessage::PagePart {
                id,
                bytes: URL_SAFE_NO_PAD.encode(part),
                last: index == last,
            },
        )
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
