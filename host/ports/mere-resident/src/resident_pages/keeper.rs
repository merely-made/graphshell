use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use site_model::MAX_ENCODED_SNAPSHOT_BYTES;
use site_model::published_pages::{
    PageRouteName, PublishedPageAddressV1, PublishedPageStateV1, valid_page_id,
    validate_page_title, validate_route_list,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use transport::{Alpn, PeerID, Transport};

use super::PublishedPagesService;
use crate::sync::personal_sync_host::PersonalSyncHost;

pub const KEEPER_ALPN: &str = "mere/published-pages-keeper/v1";
const AT_ONCE: usize = 8;
const FIRST_STREAM: Duration = Duration::from_secs(15);
const DIAL_TIMEOUT: Duration = Duration::from_secs(20);
const SYNC_INTERVAL: Duration = Duration::from_secs(2);
const MAX_KEEPER_WIRE_BYTES: usize = MAX_ENCODED_SNAPSHOT_BYTES + 2 * 1024 * 1024;
const MAX_KEEPER_REPLY_BYTES: usize = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeeperPageReport {
    pub addresses: Vec<PublishedPageAddressV1>,
    pub state: PublishedPageStateV1,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum KeeperRequest {
    Publish {
        page_id: String,
        title: String,
        routes: Vec<PageRouteName>,
        resume_on_restart: bool,
        log: [u8; 32],
        editions: Vec<u8>,
        snapshot: Vec<u8>,
    },
    Stop {
        page_id: String,
    },
    Remove {
        page_id: String,
    },
    Status {
        page_id: String,
    },
}

impl KeeperRequest {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Publish {
                page_id,
                title,
                routes,
                editions,
                snapshot,
                ..
            } => {
                if !valid_page_id(page_id) {
                    return Err("invalid page id".into());
                }
                validate_page_title(title)?;
                validate_route_list(routes)?;
                if editions.is_empty() || snapshot.is_empty() {
                    return Err("keeper publish requires signed editions and snapshot".into());
                }
                if snapshot.len() > MAX_ENCODED_SNAPSHOT_BYTES {
                    return Err("snapshot exceeds 24 MiB limit".into());
                }
                Ok(())
            }
            Self::Stop { page_id } | Self::Remove { page_id } | Self::Status { page_id } => {
                if !valid_page_id(page_id) {
                    return Err("invalid page id".into());
                }
                Ok(())
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "snake_case")]
pub enum KeeperReply {
    Report(KeeperPageReport),
    Removed,
    Refused { reason: String },
}

#[derive(Debug)]
pub(super) enum KeeperCallError {
    #[allow(dead_code)]
    Unreachable(String),
    Refused(String),
}

pub(super) async fn call_keeper(
    host: &PersonalSyncHost,
    device: [u8; 32],
    request: &KeeperRequest,
) -> Result<KeeperReply, KeeperCallError> {
    if !host.is_own_device(&device) {
        return Err(KeeperCallError::Refused(
            "that computer is not paired with this one".into(),
        ));
    }
    let peer = PeerID::from_bytes(&device)
        .map_err(|error| KeeperCallError::Refused(error.to_string()))?;
    let payload = chirograph::wire::encode(request)
        .map_err(|error| KeeperCallError::Refused(error.to_string()))?;
    let exchange = async {
        let mut stream = host
            .stage_transport()
            .connect(peer, Alpn::new(KEEPER_ALPN))
            .await
            .map_err(|error| error.to_string())?;
        stream
            .write_all(&payload)
            .await
            .map_err(|error| error.to_string())?;
        stream.shutdown().await.map_err(|error| error.to_string())?;
        let mut answer = Vec::new();
        (&mut stream)
            .take(MAX_KEEPER_REPLY_BYTES as u64 + 1)
            .read_to_end(&mut answer)
            .await
            .map_err(|error| error.to_string())?;
        if answer.is_empty() {
            return Err("paired keeper closed the connection without replying".into());
        }
        if answer.len() > MAX_KEEPER_REPLY_BYTES {
            return Err("paired keeper reply exceeded size limit".into());
        }
        chirograph::wire::decode::<KeeperReply>(&answer).map_err(|error| error.to_string())
    };
    let reply = tokio::time::timeout(DIAL_TIMEOUT, exchange)
        .await
        .map_err(|_| KeeperCallError::Unreachable("paired computer did not answer in time".into()))?
        .map_err(KeeperCallError::Unreachable)?;
    match reply {
        KeeperReply::Refused { reason } => Err(KeeperCallError::Refused(reason)),
        other => Ok(other),
    }
}

pub async fn receive_paired_pages(
    host: Arc<PersonalSyncHost>,
    service: Arc<tokio::sync::Mutex<PublishedPagesService>>,
) {
    let carrier = host.stage_transport();
    let alpn = Alpn::new(KEEPER_ALPN);
    if let Err(error) = carrier.register_bounded_alpn(alpn.clone(), AT_ONCE, FIRST_STREAM) {
        tracing::warn!(%error, "published-pages keeper cannot listen to paired devices");
        return;
    }
    loop {
        let Ok((session, _)) = carrier.accept_observed(alpn.clone()).await else {
            break;
        };
        let peer_bytes = session.peer.map(|peer| peer.to_bytes());
        let own = session.is_transport_authenticated()
            && peer_bytes.is_some_and(|peer| host.is_own_device(&peer));
        let Some(peer) = peer_bytes.filter(|_| own) else {
            tracing::warn!("published-pages keeper refused a device that is not paired");
            continue;
        };
        let service = Arc::clone(&service);
        tokio::spawn(async move {
            let mut stream = session.stream;
            let read = async {
                let mut raw = Vec::new();
                (&mut stream)
                    .take(MAX_KEEPER_WIRE_BYTES as u64 + 1)
                    .read_to_end(&mut raw)
                    .await
                    .map_err(|error| error.to_string())?;
                if raw.len() > MAX_KEEPER_WIRE_BYTES {
                    return Err("published-page keeper request exceeds size limit".into());
                }
                let req = chirograph::wire::decode::<KeeperRequest>(&raw)
                    .map_err(|error| format!("invalid keeper request: {error}"))?;
                req.validate()?;
                Ok(req)
            };
            let reply = match tokio::time::timeout(DIAL_TIMEOUT, read).await {
                Ok(Ok(request)) => service.lock().await.handle_keeper_request(peer, request).await,
                Ok(Err(reason)) => KeeperReply::Refused { reason },
                Err(_) => KeeperReply::Refused {
                    reason: "keeper request timed out".into(),
                },
            };
            if let Ok(bytes) = chirograph::wire::encode(&reply) {
                let _ = stream.write_all(&bytes).await;
                let _ = stream.shutdown().await;
            }
        });
    }
    carrier.stop_accepting(&alpn);
}

pub fn spawn_keeper_sync(
    host: &Arc<PersonalSyncHost>,
    service: Arc<tokio::sync::Mutex<PublishedPagesService>>,
) -> tokio::task::JoinHandle<()> {
    let weak_host = Arc::downgrade(host);
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(SYNC_INTERVAL).await;
            if weak_host.upgrade().is_none() {
                break;
            }
            let mut guard = service.lock().await;
            if guard.is_shut_down() || weak_host.upgrade().is_none() {
                break;
            }
            guard.sync_paired_keepers().await;
        }
    })
}
