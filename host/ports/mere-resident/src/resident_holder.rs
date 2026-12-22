use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use dramatis_resident::custody_host::{PersonaIndex, resolve_persona};
use muniment::RedbBackend;
use murm_holder::{Agreement, HolderNode, Retention};
use murm_resolve::{Hint, NoiseTcpAdapter, P2pandaAdapter, Resolver, release_alpn};
use murm_sync::IrohOverlay;
use murm_sync::overlay::HostPolicy;
use murm_sync::sync_lane::SyncLane;
use personae::{DeviceKeyProvider, DeviceKeypair, Ed25519Keypair, PersonaId};
use serde::{Deserialize, Serialize};
use stickleback::edition::edition_topic;
use tokio::sync::{Semaphore, oneshot, watch};
use transport::security::SetupLimits;
use transport::{IrohTransport, Transport};

use crate::settings::parse_hex32;

pub const HOLDER_LABEL: &[u8] = b"release-holder";
const MAX_READERS: usize = 16;
const ACCEPT_RETRY: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct HeldLogSettings {
    pub log: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hints: Vec<String>,
    #[serde(default = "default_max_editions")]
    pub max_editions: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold_until_ms: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct HolderLaneSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persona: Option<PersonaId>,
    pub max_logs: usize,
    pub refresh_minutes: u32,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub peer_tickets: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub logs: Vec<HeldLogSettings>,
}

fn default_max_editions() -> usize {
    256
}

impl Default for HolderLaneSettings {
    fn default() -> Self {
        Self {
            persona: None,
            max_logs: 64,
            refresh_minutes: 60,
            peer_tickets: Vec::new(),
            logs: Vec::new(),
        }
    }
}

impl HolderLaneSettings {
    pub fn agreements(&self) -> Result<Vec<Agreement>, String> {
        self.logs
            .iter()
            .map(|held| {
                let hints = held
                    .hints
                    .iter()
                    .map(|hint| Hint::parse(hint).map_err(|error| format!("{error}: {hint}")))
                    .collect::<Result<_, _>>()?;
                Ok(Agreement {
                    log: parse_hex32(&held.log).map_err(|error| error.to_string())?,
                    retention: Retention {
                        max_editions: held.max_editions,
                        hold_until_ms: held.hold_until_ms.unwrap_or(u64::MAX),
                    },
                    hints,
                })
            })
            .collect()
    }
}

pub enum HolderLane {
    Off,
    Unavailable(String),
    Open(ResidentHolder),
}

impl HolderLane {
    pub async fn open(
        data_root: &Path,
        settings: Option<&HolderLaneSettings>,
        policy: HostPolicy,
        personas: Arc<dyn PersonaIndex>,
        keys: &dyn DeviceKeyProvider,
    ) -> Self {
        let Some(settings) = settings else {
            return Self::Off;
        };
        let opened = async {
            let persona = resolve_persona(personas, settings.persona).await?;
            let key = keys
                .device_carrier(persona, HOLDER_LABEL)
                .map_err(|error| error.to_string())?;
            let root = data_root
                .join("release-holder")
                .join(persona.as_uuid().to_string());
            ResidentHolder::open(root, key, settings, policy).await
        };
        match opened.await {
            Ok(holder) => Self::Open(holder),
            Err(reason) => Self::Unavailable(reason),
        }
    }

    pub async fn close(self) -> Result<(), String> {
        match self {
            Self::Open(holder) => holder.close().await,
            Self::Off | Self::Unavailable(_) => Ok(()),
        }
    }
}

pub struct ResidentHolder {
    ticket: String,
    stop: watch::Sender<bool>,
    worker: thread::JoinHandle<()>,
}

struct Lane {
    node: Rc<HolderNode<RedbBackend>>,
    carrier: Arc<IrohTransport>,
    resolver: Resolver,
    agreements: Vec<Agreement>,
    refresh: Duration,
}

impl ResidentHolder {
    pub async fn open(
        root: PathBuf,
        key: DeviceKeypair,
        settings: &HolderLaneSettings,
        policy: HostPolicy,
    ) -> Result<Self, String> {
        let agreements = settings.agreements()?;
        let settings = settings.clone();
        let (stop, stopped) = watch::channel(false);
        let (ready, opened) = oneshot::channel();
        let worker = thread::Builder::new()
            .name("release-holder".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = ready.send(Err(error.to_string()));
                        return;
                    },
                };
                tokio::task::LocalSet::new().block_on(&runtime, async move {
                    match Lane::bind(&root, &key, &settings, agreements, policy).await {
                        Ok((lane, ticket)) => {
                            let _ = ready.send(Ok(ticket));
                            lane.run(stopped).await;
                        },
                        Err(error) => {
                            let _ = ready.send(Err(error));
                        },
                    }
                });
            })
            .map_err(|error| error.to_string())?;
        let ticket = opened
            .await
            .map_err(|_| "the release holder stopped while opening".to_string())??;
        Ok(Self {
            ticket,
            stop,
            worker,
        })
    }

    pub fn ticket(&self) -> &str {
        &self.ticket
    }

    pub async fn close(self) -> Result<(), String> {
        let _ = self.stop.send(true);
        tokio::task::spawn_blocking(move || self.worker.join())
            .await
            .map_err(|error| error.to_string())?
            .map_err(|_| "the release holder panicked".to_string())
    }
}

impl Lane {
    async fn bind(
        root: &Path,
        key: &DeviceKeypair,
        settings: &HolderLaneSettings,
        agreements: Vec<Agreement>,
        policy: HostPolicy,
    ) -> Result<(Self, String), String> {
        let text = |error: &dyn std::fmt::Display| error.to_string();
        std::fs::create_dir_all(root).map_err(|error| text(&error))?;
        let backend = RedbBackend::open(root.join("editions.redb")).map_err(|e| text(&e))?;
        let signer = Ed25519Keypair::from_seed(key.to_seed());
        let node = HolderNode::new(backend, signer.clone(), settings.max_logs);
        node.settle(&agreements).await.map_err(|e| text(&e))?;

        let builder = IrohTransport::builder_for(key).alpns(vec![release_alpn()]);
        let carrier = policy.configure_carrier(builder).bind().await;
        let carrier = Arc::new(carrier.map_err(|e| text(&e))?);
        let overlay = policy.configure_overlay(IrohOverlay::builder().discovery());
        let overlay = overlay.mount(carrier.clone()).await.map_err(|e| text(&e))?;
        for ticket in &settings.peer_tickets {
            if let Err(error) = overlay.add_peer_ticket(ticket).await {
                tracing::warn!(%error, "release holder ignores a peer ticket");
            }
        }
        let topics: Vec<_> = agreements
            .iter()
            .map(|held| *edition_topic(&held.log).as_bytes())
            .collect();
        overlay
            .set_topics(overlay.local_peer_id(), &topics)
            .await
            .map_err(|e| text(&e))?;
        let ticket = overlay.ticket().await.map_err(|e| text(&e))?;
        let lane = Self {
            node: Rc::new(node),
            carrier,
            resolver: Resolver::new()
                .with(P2pandaAdapter::new(overlay))
                .with(NoiseTcpAdapter::new(signer)),
            agreements,
            refresh: Duration::from_secs(60 * u64::from(settings.refresh_minutes.max(1))),
        };
        Ok((lane, ticket))
    }

    async fn run(self, mut stopped: watch::Receiver<bool>) {
        let serving = tokio::task::spawn_local(serve(self.node.clone(), self.carrier.clone()));
        let refreshing = async {
            let mut tick = tokio::time::interval(self.refresh);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                self.refresh_once().await;
            }
        };
        tokio::select! {
            _ = stopped.wait_for(|stop| *stop) => {},
            () = refreshing => {},
        }
        serving.abort();
        let _ = serving.await;
    }

    async fn refresh_once(&self) {
        let round = self
            .node
            .refresh(&self.resolver, &self.agreements, now_ms())
            .await;
        for (log, result) in round {
            let log = crate::settings::hex32(&log);
            match result {
                Ok(got) => tracing::info!(%log, head = got.after, added = got.added, "held log read"),
                Err(error) => tracing::warn!(%log, %error, "held log not read"),
            }
        }
    }
}

async fn serve(node: Rc<HolderNode<RedbBackend>>, carrier: Arc<IrohTransport>) {
    let lane = Rc::new(SyncLane::new(release_alpn(), MAX_READERS, SetupLimits::default()));
    let slots = Arc::new(Semaphore::new(MAX_READERS));
    let mut readers = tokio::task::JoinSet::new();
    loop {
        while readers.try_join_next().is_some() {}
        let slot = slots.clone().acquire_owned().await;
        let accepted = match carrier.accept(release_alpn()).await {
            Ok(accepted) => accepted,
            Err(error) => {
                tracing::warn!(%error, "release holder could not accept a reader");
                tokio::time::sleep(ACCEPT_RETRY).await;
                continue;
            },
        };
        let (lane, service) = (lane.clone(), node.service());
        readers.spawn_local(async move {
            let _slot = slot;
            if let Err(error) = lane.serve_native(accepted, |_| true, service).await {
                tracing::debug!(%error, "release holder session ended early");
            }
        });
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}
