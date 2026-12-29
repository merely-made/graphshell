#[cfg(not(windows))]
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::RwLock;

use crate::door::browser_carrier::{
    AllowedExtensions, BrowserCarrierError, BrowserLauncher, read_native_message_async,
    write_native_message_async,
};
use crate::door::browser_host::{BrowserHostError, serve_identity_native_messages_with_cards};
use crate::door::clip_keeping::ClipShelf;
use crate::door::identity_endpoint::{SupplementalCard, TransferDecisions};
use crate::door::resident_identity::ResidentIdentity;
use chirograph::ContentHash;
use djinn::door::local_endpoint::LocalListener;
use ostiary::local_endpoint::{LocalStream, connect_local};

pub const DEVICE_ENDPOINT_ENV: &str = "GRAPHSHELL_DEVICE_ENDPOINT";
const BROKER_HELLO_SCHEMA: &str = "mere.graphshell/device-broker-hello/v1";

#[derive(Clone, Default)]
pub struct DeviceSurface {
    pub cards: Vec<SupplementalCard>,
    pub released_blobs: Vec<(ContentHash, Vec<u8>)>,
    pub decisions: TransferDecisions,
    pub blob_reader: Option<Arc<BlobReader>>,
    pub clip_shelf: Option<Arc<dyn ClipShelf>>,
    pub friend_writes: Option<Arc<dyn super::friend_writes::FriendWrites>>,
}

pub type BlobReader = dyn Fn(&ContentHash) -> Option<Vec<u8>> + Send + Sync;

impl std::fmt::Debug for DeviceSurface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceSurface")
            .field("cards", &self.cards.len())
            .field("released_blobs", &self.released_blobs.len())
            .field("decisions", &self.decisions)
            .field("blob_reader", &self.blob_reader.is_some())
            .field("clip_shelf", &self.clip_shelf.is_some())
            .finish()
    }
}

pub type DeviceSurfaceHandle = Arc<RwLock<DeviceSurface>>;

#[cfg(windows)]
const DEFAULT_WINDOWS_DEVICE_ENDPOINT: &str = r"\\.\pipe\graphshell-device-browser";

#[derive(Debug, thiserror::Error)]
pub enum DeviceBrokerError {
    #[error(transparent)]
    Carrier(#[from] BrowserCarrierError),
    #[error(transparent)]
    BrowserHost(#[from] BrowserHostError),
    #[error("device broker rejected its private hello")]
    WrongSchema,
    #[error("device broker stream ended before its private hello")]
    MissingHello,
    #[error("device broker transport failed: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct DeviceBrokerHello {
    schema: String,
    launcher: BrowserLauncher,
}

impl DeviceBrokerHello {
    fn new(launcher: BrowserLauncher) -> Self {
        Self {
            schema: BROKER_HELLO_SCHEMA.to_string(),
            launcher,
        }
    }

    fn accept(self) -> Result<BrowserLauncher, DeviceBrokerError> {
        if self.schema != BROKER_HELLO_SCHEMA {
            return Err(DeviceBrokerError::WrongSchema);
        }
        Ok(self.launcher)
    }
}

pub fn configured_device_endpoint() -> String {
    std::env::var(DEVICE_ENDPOINT_ENV)
        .ok()
        .filter(|endpoint| !endpoint.trim().is_empty())
        .unwrap_or_else(default_device_endpoint)
}

pub fn default_device_endpoint() -> String {
    #[cfg(windows)]
    {
        DEFAULT_WINDOWS_DEVICE_ENDPOINT.to_string()
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(personae::default_vault_dir)
            .join("graphshell-device.sock")
            .display()
            .to_string()
    }
}

pub async fn relay_browser_native_messages(
    endpoint: &str,
    launcher: BrowserLauncher,
) -> Result<(), DeviceBrokerError> {
    let mut stream = connect_local(endpoint).await?;
    write_native_message_async(&mut stream, &DeviceBrokerHello::new(launcher)).await?;
    let (mut device_reader, mut device_writer) = tokio::io::split(stream);
    let mut browser_reader = tokio::io::stdin();
    let mut browser_writer = tokio::io::stdout();

    let browser_to_device = async {
        tokio::io::copy(&mut browser_reader, &mut device_writer).await?;
        tokio::io::AsyncWriteExt::shutdown(&mut device_writer).await
    };
    let device_to_browser = async {
        tokio::io::copy(&mut device_reader, &mut browser_writer).await?;
        tokio::io::AsyncWriteExt::flush(&mut browser_writer).await
    };
    tokio::try_join!(browser_to_device, device_to_browser)?;
    Ok(())
}

pub async fn serve_browser_broker<A>(
    endpoint: &str,
    personae: Arc<A>,
    allowlist: AllowedExtensions,
    session_duration_ms: u64,
) -> Result<(), DeviceBrokerError>
where
    A: ResidentIdentity,
{
    serve(endpoint, personae, allowlist, session_duration_ms, None).await
}

pub async fn serve_browser_broker_with_cards<A>(
    endpoint: &str,
    personae: Arc<A>,
    allowlist: AllowedExtensions,
    session_duration_ms: u64,
    surface: DeviceSurfaceHandle,
) -> Result<(), DeviceBrokerError>
where
    A: ResidentIdentity,
{
    serve(
        endpoint,
        personae,
        allowlist,
        session_duration_ms,
        Some(surface),
    )
    .await
}

async fn serve_connection<A, R, W>(
    reader: &mut R,
    writer: &mut W,
    personae: Arc<A>,
    allowlist: &AllowedExtensions,
    session_duration_ms: u64,
    surface: Option<DeviceSurfaceHandle>,
) -> Result<(), DeviceBrokerError>
where
    A: ResidentIdentity,
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let hello = read_native_message_async::<_, DeviceBrokerHello>(reader)
        .await?
        .ok_or(DeviceBrokerError::MissingHello)?;
    let launcher = hello.accept()?;
    allowlist.admit(&launcher)?;
    let surface = match surface {
        Some(surface) => surface.read().await.clone(),
        None => DeviceSurface::default(),
    };
    let summary = serve_identity_native_messages_with_cards(
        personae.as_ref(),
        Arc::clone(&personae),
        launcher,
        reader,
        writer,
        session_duration_ms,
        surface,
    )
    .await?;
    if let Some(summary) = summary {
        tracing::info!(
            answered = summary.answered,
            end = ?summary.end,
            "browser device session ended"
        );
    }
    Ok(())
}

async fn serve<A>(
    endpoint: &str,
    personae: Arc<A>,
    allowlist: AllowedExtensions,
    session_duration_ms: u64,
    surface: Option<DeviceSurfaceHandle>,
) -> Result<(), DeviceBrokerError>
where
    A: ResidentIdentity,
{
    let listener = LocalListener::bind(endpoint, "browser").await?;
    serve_browser_broker_on(listener, personae, allowlist, session_duration_ms, surface).await
}

pub async fn serve_browser_broker_on<A>(
    listener: LocalListener,
    personae: Arc<A>,
    allowlist: AllowedExtensions,
    session_duration_ms: u64,
    surface: Option<DeviceSurfaceHandle>,
) -> Result<(), DeviceBrokerError>
where
    A: ResidentIdentity,
{
    listener
        .serve(move |stream: Box<dyn LocalStream>| {
            let personae = Arc::clone(&personae);
            let allowlist = allowlist.clone();
            let surface = surface.clone();
            async move {
                let (mut reader, mut writer) = tokio::io::split(stream);
                if let Err(error) = serve_connection(
                    &mut reader,
                    &mut writer,
                    personae,
                    &allowlist,
                    session_duration_ms,
                    surface,
                )
                .await
                {
                    tracing::warn!(%error, "browser device session failed");
                }
            }
        })
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_app_endpoint_is_distinct_from_the_browser_one() {
        assert_ne!(
            ostiary::app_admission::default_app_endpoint(),
            super::configured_device_endpoint(),
            "a first-party app must not land on the browser endpoint",
        );
    }
}
