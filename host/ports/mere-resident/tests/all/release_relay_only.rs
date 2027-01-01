use std::sync::{Arc, Mutex};
use std::time::Duration;

use mere_resident::resident_holder::{HeldLogSettings, HolderLaneSettings, ResidentHolder};
use mere_resident::settings::hex32;
use muniment::MemoryBackend;
use murm_resolve::{EditionStore, release_alpn};
use murm_sync::sync_lane::SyncLane;
use murm_sync::{StreamSession, StreamSync, StreamSyncError, StreamSyncLimits, StreamSyncOutcome};
use personae::UnassociatedKeypair;
use stickleback::edition::{EditionExt, edition_topic};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use transport::security::SetupLimits;
use transport::{IrohTransport, PeerAddr, PeerID, RelayUrl};

use super::release_web::{Publisher, custody, open_holder, relay};

/// Sends one holder request and keeps the first byte of the answer, which is 0 for "not held".
struct Request {
    log: [u8; 32],
    kind: u8,
    rest: Vec<u8>,
    told: Arc<Mutex<Option<u8>>>,
}

impl StreamSession for Request {
    async fn run<St>(
        self,
        mut stream: St,
        limits: StreamSyncLimits,
    ) -> Result<StreamSyncOutcome, StreamSyncError>
    where
        St: AsyncRead + AsyncWrite + Unpin,
    {
        let failed = |error: std::io::Error| StreamSyncError::Protocol(error.to_string());
        let mut bytes = vec![self.kind, 1];
        bytes.extend_from_slice(&self.log);
        bytes.extend_from_slice(&self.rest);
        stream.write_all(&bytes).await.map_err(failed)?;
        stream.flush().await.map_err(failed)?;
        let mut told = [0u8; 1];
        stream.read_exact(&mut told).await.map_err(failed)?;
        *self.told.lock().unwrap() = Some(told[0]);
        if self.kind != b'P' || told[0] == 0 {
            return Ok(StreamSyncOutcome::default());
        }
        let nothing = EditionStore::new(MemoryBackend::new());
        StreamSync::<_, u64, EditionExt, _>::new(edition_topic(&self.log), nothing, |_| {
            std::future::ready(false)
        })
        .run(stream, limits)
        .await
    }
}

pub(super) struct Stranger {
    carrier: IrohTransport,
    holder: PeerID,
}

impl Stranger {
    pub(super) async fn of(holder: &ResidentHolder, relay: Option<&RelayUrl>) -> Self {
        let builder = IrohTransport::builder_for(&UnassociatedKeypair::generate())
            .alpns(vec![release_alpn()]);
        let builder = match relay {
            Some(relay) => builder.relay_url(relay.clone()).relay_only(),
            None => builder.loopback(),
        };
        let carrier = builder.bind().await.unwrap();
        let holder = carrier.add_peer_ticket(holder.ticket()).await.unwrap();
        Self { carrier, holder }
    }

    pub(super) async fn asks(&self, kind: u8, log: [u8; 32], rest: &[u8]) -> Option<u8> {
        let told = Arc::new(Mutex::new(None));
        let request = Request {
            log,
            kind,
            rest: rest.to_vec(),
            told: told.clone(),
        };
        let lane = SyncLane::new(release_alpn(), 4, SetupLimits::default());
        let _ = lane.dial_native(&self.carrier, self.holder, request).await;
        let told = *told.lock().unwrap();
        told
    }

    pub(super) async fn can_read(&self, log: [u8; 32], patience: Duration) -> bool {
        let read = async {
            while self.asks(b'R', log, &[]).await != Some(1) {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        };
        tokio::time::timeout(patience, read).await.is_ok()
    }
}

pub(super) fn direct_ticket() -> String {
    let key = UnassociatedKeypair::generate().public_key().to_bytes();
    let nowhere = [PeerAddr::Direct("127.0.0.1:9".parse().unwrap())];
    transport::encode_peer_ticket(PeerID::from_bytes(&key).unwrap(), &nowhere).unwrap()
}

pub(super) fn direct_hint() -> String {
    let key = UnassociatedKeypair::generate().public_key().to_bytes();
    format!("noise+tcp://127.0.0.1:9/{}", hex32(&key))
}

pub(super) fn relay_only_settings(publisher: &Publisher) -> HolderLaneSettings {
    HolderLaneSettings {
        relay_only: true,
        peer_tickets: vec![direct_ticket(), publisher.ticket.clone()],
        logs: vec![HeldLogSettings {
            log: hex32(&publisher.log),
            hints: vec![direct_hint(), publisher.hint.clone()],
            max_editions: 8,
            hold_until_ms: None,
            max_content_bytes: 1024 * 1024,
        }],
        ..HolderLaneSettings::default()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_relay_only_holder_with_direct_entries_opens_and_refreshes_over_iroh() {
    let (_server, relay) = relay().await;
    let temp = tempfile::tempdir().unwrap();
    let custody = custody(temp.path());
    let root = temp.path().join("data");
    let work = tokio::task::LocalSet::new();
    work.run_until(async {
        let publisher = Publisher::start(&relay, false).await;
        let settings = relay_only_settings(&publisher);
        let holder = open_holder(&root, &custody, &relay, settings).await;
        let holder = holder.unwrap();
        let stranger = Stranger::of(&holder, Some(&relay)).await;
        assert!(
            stranger
                .can_read(publisher.log, Duration::from_secs(30))
                .await
        );
        publisher.serving.abort();
        holder.close().await.unwrap();
    })
    .await;
}
