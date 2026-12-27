use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use dramatis_resident::custody_host::{PersonaIndex, resolve_persona};
use muniment::{MemoryBackend, RedbBackend};
use murm_holder::{Agreement, HolderNode, Retention};
use murm_resolve::{Hint, NoiseTcpAdapter, P2pandaAdapter, Resolver, release_alpn};
use murm_sync::IrohOverlay;
use murm_sync::overlay::HostPolicy;
use murm_sync::sync_lane::SyncLane;
use personae::{DeviceKeyProvider, DeviceKeypair, Ed25519Keypair, PersonaId};
use release_gateway::{Gateway, HttpListenerPolicyV1, Route, Shelf};
use serde::{Deserialize, Serialize};
use stickleback::edition::encode_evidence;
use tokio::net::TcpListener;
use tokio::sync::{Notify, Semaphore, mpsc, oneshot, watch};
use transport::security::SetupLimits;
use transport::{IrohTransport, PeerAddr, Transport, decode_peer_ticket};

use crate::settings::parse_hex32;
use crate::sync::personal_sync_host::PersonalSyncHost;

mod onion;
mod own_devices;
use onion::Onion;
pub use own_devices::{HeldHere, OwnDeviceSettings, PairedShelf, leave_with};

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
    #[serde(default = "default_max_content_bytes")]
    pub max_content_bytes: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WebSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listener: Option<HttpListenerPolicyV1>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub onion: bool,
    pub logs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub front: Option<String>,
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
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub relay_only: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub web: Option<WebSettings>,
    pub own_devices: OwnDeviceSettings,
}

fn default_max_editions() -> usize {
    256
}

fn default_max_content_bytes() -> u64 {
    64 * 1024 * 1024
}

struct Web {
    listener: Option<HttpListenerPolicyV1>,
    onion: bool,
    logs: Vec<[u8; 32]>,
    front: Option<[u8; 32]>,
}

impl Default for HolderLaneSettings {
    fn default() -> Self {
        Self {
            persona: None,
            max_logs: 64,
            refresh_minutes: 60,
            peer_tickets: Vec::new(),
            logs: Vec::new(),
            relay_only: false,
            web: None,
            own_devices: OwnDeviceSettings::default(),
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
                        max_content_bytes: held.max_content_bytes,
                        hold_until_ms: held.hold_until_ms.unwrap_or(u64::MAX),
                    },
                    hints,
                })
            })
            .collect()
    }

    fn web(&self, held: &[Agreement]) -> Result<Option<Web>, String> {
        let Some(web) = &self.web else {
            return Ok(None);
        };
        match &web.listener {
            Some(listener) => listener.check().map_err(|error| error.to_string())?,
            None if !web.onion => {
                return Err("web pages need a `listener`, `onion`, or both".into());
            },
            None => {},
        }
        if !self.relay_only {
            return Err(
                "web pages need `relay_only`, so this holder never learns a publisher's address"
                    .into(),
            );
        }
        for ticket in &self.peer_tickets {
            let (_, addrs) = decode_peer_ticket(ticket).map_err(|error| error.to_string())?;
            if addrs.iter().any(|addr| matches!(addr, PeerAddr::Direct(_))) {
                return Err(
                    "a peer ticket gives a direct address; ask for a relay-only one".into(),
                );
            }
        }
        let key = |text: &String| parse_hex32(text).map_err(|error| error.to_string());
        let logs = web.logs.iter().map(key).collect::<Result<Vec<_>, _>>()?;
        for log in &logs {
            let name = crate::settings::hex32(log);
            let Some(agreement) = held.iter().find(|agreement| agreement.log == *log) else {
                return Err(format!("web log {name} is not among the held logs"));
            };
            if agreement.retention.max_content_bytes == 0 {
                return Err(format!("web log {name} keeps no pages"));
            }
            if agreement
                .hints
                .iter()
                .any(|hint| matches!(hint, Hint::NoiseTcp { .. }))
            {
                return Err(format!(
                    "web log {name} has a hint that is a direct address"
                ));
            }
        }
        let front = web.front.as_ref().map(key).transpose()?;
        if front.is_some_and(|front| !logs.contains(&front)) {
            return Err("the front page is not among the web logs".into());
        }
        Ok(Some(Web {
            listener: web.listener.clone(),
            onion: web.onion,
            front: front.or_else(|| (logs.len() == 1).then(|| logs[0])),
            logs,
        }))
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

struct Opened {
    ticket: String,
    web: Option<SocketAddr>,
    onion: Option<String>,
}

pub struct ResidentHolder {
    ticket: String,
    web: Option<SocketAddr>,
    onion: Option<String>,
    own: Option<mpsc::Sender<own_devices::Arrival>>,
    stop: watch::Sender<bool>,
    worker: thread::JoinHandle<()>,
}

struct Lane {
    node: Rc<HolderNode<RedbBackend>>,
    carrier: Arc<IrohTransport>,
    resolver: Resolver,
    overlay: Rc<P2pandaAdapter>,
    agreements: Vec<Agreement>,
    refresh: Duration,
    web: Option<WebPages>,
}

struct WebPages {
    shelf: Arc<Shelf<MemoryBackend>>,
    logs: Vec<[u8; 32]>,
    listener: Option<(TcpListener, usize)>,
    onion: Option<Onion>,
    front: Option<[u8; 32]>,
}

impl WebPages {
    async fn open(web: Web, root: &Path) -> Result<Self, String> {
        let listener = match &web.listener {
            Some(policy) => {
                let bound = Gateway::<MemoryBackend>::bind(policy).await?;
                Some((bound, policy.connections))
            },
            None => None,
        };
        Ok(Self {
            shelf: Arc::new(Shelf::new(MemoryBackend::new())),
            listener,
            onion: web.onion.then(|| Onion::open(root)).transpose()?,
            logs: web.logs,
            front: web.front,
        })
    }
}

impl ResidentHolder {
    pub async fn open(
        root: PathBuf,
        key: DeviceKeypair,
        settings: &HolderLaneSettings,
        policy: HostPolicy,
    ) -> Result<Self, String> {
        let agreements = settings.agreements()?;
        let web = settings.web(&agreements)?;
        let settings = settings.clone();
        let (stop, stopped) = watch::channel(false);
        let (ready, opened) = oneshot::channel();
        let (own, arrivals) = mpsc::channel(own_devices::AT_ONCE);
        let own = (settings.own_devices.max_logs > 0).then_some(own);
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
                    match Lane::bind(&root, &key, &settings, agreements, web, policy).await {
                        Ok((lane, opened)) => {
                            let _ = ready.send(Ok(opened));
                            lane.run(stopped, arrivals).await;
                        },
                        Err(error) => {
                            let _ = ready.send(Err(error));
                        },
                    }
                });
            })
            .map_err(|error| error.to_string())?;
        let Opened { ticket, web, onion } = opened
            .await
            .map_err(|_| "the release holder stopped while opening".to_string())??;
        Ok(Self {
            ticket,
            web,
            onion,
            own,
            stop,
            worker,
        })
    }

    pub fn ticket(&self) -> &str {
        &self.ticket
    }

    pub fn web_address(&self) -> Option<SocketAddr> {
        self.web
    }

    pub fn onion_address(&self) -> Option<&str> {
        self.onion.as_deref()
    }

    /// Keeps logs that devices paired with `host` leave here. None when settings refuse it.
    pub fn receive_from(
        &self,
        host: Arc<PersonalSyncHost>,
    ) -> Option<impl Future<Output = ()> + Send + 'static> {
        Some(own_devices::receive(host, self.own.clone()?))
    }

    pub fn held_here(&self) -> Option<HeldHere> {
        self.own.clone().map(HeldHere)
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
        web: Option<Web>,
        mut policy: HostPolicy,
    ) -> Result<(Self, Opened), String> {
        let text = |error: &dyn std::fmt::Display| error.to_string();
        std::fs::create_dir_all(root).map_err(|error| text(&error))?;
        let backend = RedbBackend::open(root.join("editions.redb")).map_err(|e| text(&e))?;
        let signer = Ed25519Keypair::from_seed(key.to_seed());
        let own = settings.own_devices.allowance();
        let max_logs = settings.max_logs + own.map_or(0, |own| own.max_logs);
        if agreements.len() > settings.max_logs {
            return Err(format!("more than {} logs are listed", settings.max_logs));
        }
        let mut node = HolderNode::new(backend, signer.clone(), max_logs);
        if let Some(own) = own {
            node.allow_own_devices(own);
        }
        node.settle(&agreements).await.map_err(|e| text(&e))?;

        let mut builder = IrohTransport::builder_for(key).alpns(vec![release_alpn()]);
        if settings.relay_only {
            builder = builder.relay_only();
            policy.mdns = None;
        }
        let carrier = policy.configure_carrier(builder).bind().await;
        let carrier = Arc::new(carrier.map_err(|e| text(&e))?);
        let overlay = policy.configure_overlay(IrohOverlay::builder().discovery());
        let overlay = overlay.mount(carrier.clone()).await.map_err(|e| text(&e))?;
        for ticket in &settings.peer_tickets {
            if let Err(error) = overlay.add_peer_ticket(ticket).await {
                tracing::warn!(%error, "release holder ignores a peer ticket");
            }
        }
        let overlay = Rc::new(P2pandaAdapter::new(overlay));
        own_devices::announce(&overlay, &agreements, &node).await?;
        let ticket = overlay.transport().ticket().await.map_err(|e| text(&e))?;
        let web = match web {
            Some(web) => Some(WebPages::open(web, root).await?),
            None => None,
        };
        let opened = Opened {
            ticket,
            web: web
                .as_ref()
                .and_then(|web| web.listener.as_ref()?.0.local_addr().ok()),
            onion: web
                .as_ref()
                .and_then(|web| Some(web.onion.as_ref()?.address())),
        };
        let lane = Self {
            node: Rc::new(node),
            carrier,
            resolver: Resolver::new()
                .with(own_devices::Shared(overlay.clone()))
                .with(NoiseTcpAdapter::new(signer)),
            overlay,
            agreements,
            refresh: Duration::from_secs(60 * u64::from(settings.refresh_minutes.max(1))),
            web,
        };
        Ok((lane, opened))
    }

    async fn run(
        mut self,
        mut stopped: watch::Receiver<bool>,
        arrivals: mpsc::Receiver<own_devices::Arrival>,
    ) {
        let changed = Rc::new(Notify::new());
        let (node, carrier) = (self.node.clone(), self.carrier.clone());
        let mut tasks = tokio::task::JoinSet::new();
        tasks.spawn_local(serve(node.clone(), carrier, changed.clone()));
        let listed = self.agreements.clone();
        tasks.spawn_local(own_devices::take_in(
            node.clone(),
            self.overlay.clone(),
            listed,
            arrivals,
        ));
        if let Some(web) = self.web.take() {
            let gateway = |route| Arc::new(Gateway::new(web.shelf.clone(), route, web.front));
            if let Some((listener, connections)) = web.listener {
                tasks.spawn_local(gateway(Route::Clearnet).serve(listener, connections));
            }
            if let Some(onion) = web.onion {
                tasks.spawn_local(onion.serve(gateway(Route::Onion)));
            }
            tasks.spawn_local(restock(node, web.shelf, web.logs, changed.clone()));
        }
        let refreshing = async {
            let mut tick = tokio::time::interval(self.refresh);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tick.tick().await;
                changed.notify_one();
                self.refresh_once().await;
                changed.notify_one();
            }
        };
        tokio::select! {
            _ = stopped.wait_for(|stop| *stop) => {},
            () = refreshing => {},
        }
        tasks.shutdown().await;
    }

    async fn refresh_once(&self) {
        let round = self
            .node
            .refresh(&self.resolver, &self.agreements, now_ms())
            .await;
        for (log, result) in round {
            let log = crate::settings::hex32(&log);
            match result {
                Ok(got) => {
                    tracing::info!(%log, head = got.after, added = got.added, pages = got.content, pages_missing = got.content_missing, "held log read")
                },
                Err(error) => tracing::warn!(%log, %error, "held log not read"),
            }
        }
    }
}

async fn restock(
    node: Rc<HolderNode<RedbBackend>>,
    shelf: Arc<Shelf<MemoryBackend>>,
    logs: Vec<[u8; 32]>,
    changed: Rc<Notify>,
) {
    loop {
        changed.notified().await;
        shelf.keep_only(|log| node.is_agreed(log));
        for log in &logs {
            if let Err(error) = shelve(&node, &shelf, log).await {
                let log = crate::settings::hex32(log);
                tracing::warn!(%log, %error, "held release not put on the web");
            }
        }
    }
}

async fn shelve(
    node: &HolderNode<RedbBackend>,
    shelf: &Shelf<MemoryBackend>,
    log: &[u8; 32],
) -> Result<(), String> {
    let Some(chain) = node.chain(log).await.map_err(|e| e.to_string())? else {
        return Ok(());
    };
    let head = chain.head();
    let up = shelf.get(log);
    if up.is_some_and(|up| up.statement.release == head.id.to_hex()) {
        return Ok(());
    }
    let content = node.content(log, &head.body.content.digest()).await;
    let Some(content) = content.map_err(|e| e.to_string())? else {
        return Ok(());
    };
    let editions = encode_evidence(chain.operations());
    shelf
        .put(*log, editions, content, now_ms())
        .await
        .map(drop)
        .map_err(|error| error.to_string())
}

async fn serve(
    node: Rc<HolderNode<RedbBackend>>,
    carrier: Arc<IrohTransport>,
    changed: Rc<Notify>,
) {
    let lane = Rc::new(SyncLane::new(
        release_alpn(),
        MAX_READERS,
        SetupLimits::default(),
    ));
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
        let (lane, service, changed) = (lane.clone(), node.service(), changed.clone());
        readers.spawn_local(async move {
            let _slot = slot;
            if let Err(error) = lane.serve_native(accepted, |_| true, service).await {
                tracing::debug!(%error, "release holder session ended early");
            }
            changed.notify_one();
        });
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}
