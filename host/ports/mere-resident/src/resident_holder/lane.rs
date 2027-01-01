use std::cell::Cell;
use std::net::SocketAddr;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use muniment::{MemoryBackend, RedbBackend};
use murm_holder::{Agreement, HolderNode};
use murm_resolve::{Hint, NoiseTcpAdapter, P2pandaAdapter, Resolver, release_alpn};
use murm_sync::IrohOverlay;
use murm_sync::overlay::HostPolicy;
use murm_sync::sync_lane::SyncLane;
use personae::{DeviceKeypair, Ed25519Keypair};
use release_gateway::{Gateway, Route, Shelf};
use stickleback::edition::encode_evidence;
use tokio::net::TcpListener;
use tokio::sync::{Notify, Semaphore, mpsc, watch};
use transport::security::SetupLimits;
use transport::{IrohTransport, Transport};

use super::i2p::{HolderI2pStatusHandle, I2pRouter, I2pSettings};
use super::i2p_holder::{I2pReceiving, I2pWeb};
use super::i2p_refresh::I2pRefresh;
use super::iroh_logs::{IrohLogs, IrohService, Recorded, Shared, StatusNotes};
use super::onion::Onion;
use super::{ACCEPT_RETRY, HolderLaneSettings, MAX_READERS, Web, own_devices};

const NO_I2P_HINTS: &str = "skipped i2p: hints because i2p is off for the release holder";
const NO_DIRECT_HINTS: &str = "skipped noise+tcp: hints because the release holder uses i2p and \
     `relay_only`";

pub(super) struct Opened {
    pub ticket: String,
    pub i2p_ticket: Option<String>,
    pub web: Option<SocketAddr>,
    pub onion: Option<String>,
    pub i2p_web: Option<String>,
    pub i2p_status: Option<HolderI2pStatusHandle>,
    pub status_notes: watch::Receiver<Option<String>>,
    pub iroh_binds: usize,
}

pub(super) struct Lane {
    node: Rc<HolderNode<RedbBackend>>,
    iroh: Option<(Arc<IrohTransport>, Rc<P2pandaAdapter>)>,
    iroh_logs: IrohLogs,
    i2p: Option<I2pReceiving>,
    i2p_refresh: Option<(I2pRefresh, Resolver)>,
    owned_router: Option<I2pRouter>,
    resolver: Resolver,
    agreements: Rc<Vec<Agreement>>,
    refresh: Duration,
    web: Option<WebPages>,
}

struct WebPages {
    shelf: Arc<Shelf<MemoryBackend>>,
    logs: Vec<[u8; 32]>,
    listener: Option<(TcpListener, usize)>,
    onion: Option<Onion>,
    i2p: Option<I2pWeb>,
    front: Option<[u8; 32]>,
}

impl WebPages {
    async fn open(web: Web, root: &Path, router: Option<&I2pRouter>) -> Result<Self, String> {
        let listener = match &web.listener {
            Some(policy) => {
                let bound = Gateway::<MemoryBackend>::bind(policy).await?;
                Some((bound, policy.connections))
            },
            None => None,
        };
        let i2p = match web.i2p {
            true => {
                let router = router
                    .cloned()
                    .ok_or_else(|| super::i2p::MISSING_FEATURE.to_string())?;
                Some(I2pWeb::open(root, router)?)
            },
            false => None,
        };
        Ok(Self {
            shelf: Arc::new(Shelf::new(MemoryBackend::new())),
            listener,
            onion: web.onion.then(|| Onion::open(root)).transpose()?,
            i2p,
            logs: web.logs,
            front: web.front,
        })
    }
}

impl Lane {
    pub(super) async fn bind(
        root: &Path,
        key: &DeviceKeypair,
        settings: &HolderLaneSettings,
        agreements: Vec<Agreement>,
        web: Option<Web>,
        policy: HostPolicy,
        shared_router: Option<I2pRouter>,
        stopped: &watch::Receiver<bool>,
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
        let mut agreements = agreements;
        let notes = StatusNotes::new();
        let follows_direct =
            settings.iroh && web.is_none() && !(settings.relay_only && settings.i2p);
        for agreement in &mut agreements {
            agreement.hints.retain(|hint| {
                let skipped = match hint {
                    Hint::I2p(_) if !settings.i2p => NO_I2P_HINTS,
                    Hint::NoiseTcp { .. } if !follows_direct => NO_DIRECT_HINTS,
                    _ => return true,
                };
                notes.add(skipped);
                false
            });
        }

        let mut node = HolderNode::new(backend, signer.clone(), max_logs);
        if let Some(own) = own {
            node.allow_own_devices(own);
        }
        node.settle(&agreements).await.map_err(|e| text(&e))?;
        let node = Rc::new(node);

        let needs_i2p = settings.i2p || web.as_ref().is_some_and(|w| w.i2p);
        let (router, owned_router) = match (needs_i2p, shared_router) {
            (false, _) => (None, None),
            (true, Some(router)) => (Some(router), None),
            (true, None) => {
                let opened = I2pRouter::open(root.join("i2p-router"), &I2pSettings::default())?;
                (Some(opened.clone()), Some(opened))
            },
        };

        let apart = settings.iroh && settings.i2p;
        let iroh_logs = IrohLogs::open(root, &node, &agreements, apart, notes.clone()).await;
        let iroh_binds = AtomicUsize::new(0);
        let (iroh, ticket) = match settings.iroh {
            true => {
                let (carrier, overlay, ticket) = bind_iroh(
                    key,
                    settings,
                    policy,
                    &agreements,
                    &node,
                    &iroh_logs,
                    &iroh_binds,
                )
                .await?;
                (Some((carrier, overlay)), ticket)
            },
            false => (None, String::new()),
        };

        let i2p = match settings.i2p {
            true => {
                let router = router
                    .clone()
                    .ok_or_else(|| super::i2p::MISSING_FEATURE.to_string())?;
                Some(I2pReceiving::open(root, router)?)
            },
            false => None,
        };

        let web_pages = match web {
            Some(web) => Some(WebPages::open(web, root, router.as_ref()).await?),
            None => None,
        };

        let mut resolver = Resolver::new();
        if let Some((_, overlay)) = &iroh {
            resolver = resolver.with(Recorded {
                carrier: Shared {
                    overlay: overlay.clone(),
                    logs: iroh_logs.clone(),
                },
                node: node.clone(),
                logs: iroh_logs.clone(),
            });
        }
        let every = Duration::from_secs(60 * u64::from(settings.refresh_minutes.max(1)));
        let (i2p_refresh, refresh_status) = match router.as_ref().filter(|_| settings.i2p) {
            Some(router) => {
                let stopped = stopped.clone();
                let (refresh, status) = I2pRefresh::new(router, stopped, every, iroh_logs.clone());
                resolver = resolver.with(refresh.clone());
                let alone = Resolver::new().with(refresh.clone());
                (Some((refresh, alone)), Some(status))
            },
            None => (None, None),
        };
        if follows_direct {
            resolver = resolver.with(Recorded {
                carrier: NoiseTcpAdapter::new(signer),
                node: node.clone(),
                logs: iroh_logs.clone(),
            });
        }

        let i2p_status = router.map(|router| {
            HolderI2pStatusHandle::new(
                router,
                i2p.as_ref().map(I2pReceiving::status_parts),
                web_pages
                    .as_ref()
                    .and_then(|w| w.i2p.as_ref().map(I2pWeb::status_parts)),
                refresh_status,
            )
        });
        let opened = Opened {
            ticket,
            i2p_ticket: i2p.as_ref().map(I2pReceiving::ticket),
            web: web_pages
                .as_ref()
                .and_then(|w| w.listener.as_ref()?.0.local_addr().ok()),
            onion: web_pages
                .as_ref()
                .and_then(|w| Some(w.onion.as_ref()?.address())),
            i2p_web: web_pages
                .as_ref()
                .and_then(|w| Some(w.i2p.as_ref()?.address())),
            i2p_status,
            status_notes: notes.watch(),
            iroh_binds: iroh_binds.load(Ordering::SeqCst),
        };
        let lane = Self {
            node,
            iroh,
            iroh_logs,
            i2p,
            i2p_refresh,
            owned_router,
            resolver,
            agreements: Rc::new(agreements),
            refresh: every,
            web: web_pages,
        };
        Ok((lane, opened))
    }

    pub(super) async fn run(
        mut self,
        mut stopped: watch::Receiver<bool>,
        arrivals: mpsc::Receiver<own_devices::Arrival>,
    ) {
        let changed = Rc::new(Notify::new());
        let node = self.node.clone();
        let mut tasks = tokio::task::JoinSet::new();
        let overlay = self.iroh.as_ref().map(|(_, overlay)| overlay.clone());
        if let Some((carrier, iroh_overlay)) = &self.iroh {
            tasks.spawn_local(serve_iroh(
                node.clone(),
                carrier.clone(),
                iroh_overlay.clone(),
                self.agreements.clone(),
                self.iroh_logs.clone(),
                changed.clone(),
            ));
        }
        if let Some(receiving) = self.i2p.take() {
            let logs = self.iroh_logs.clone();
            let serving = receiving.serve(node.clone(), logs, changed.clone(), stopped.clone());
            tasks.spawn_local(serving);
        }
        tasks.spawn_local(own_devices::take_in(
            node.clone(),
            overlay,
            self.agreements.clone(),
            self.iroh_logs.clone(),
            arrivals,
        ));
        if let Some(web) = self.web.take() {
            spawn_web_tasks(&mut tasks, web, node, changed.clone(), &stopped);
        }
        let refreshing = async {
            let mut tick = tokio::time::interval(self.refresh);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    _ = tick.tick() => {
                        changed.notify_one();
                        self.refresh_from(&self.resolver, &self.agreements).await;
                    },
                    () = self.retry_over_i2p() => {},
                }
                changed.notify_one();
            }
        };
        tokio::select! {
            _ = stopped.wait_for(|stop| *stop) => {},
            () = refreshing => {},
        }
        tasks.shutdown().await;
        if let Some(router) = self.owned_router.take() {
            let _ = router.shutdown().await;
        }
    }

    /// Reads again only the logs whose I2P holders are due, and only from those holders.
    async fn retry_over_i2p(&self) {
        let Some((refresh, resolver)) = &self.i2p_refresh else {
            return std::future::pending().await;
        };
        let due = refresh.retry().await;
        let mut agreements = Vec::new();
        for held in self
            .agreements
            .iter()
            .filter(|held| due.contains(&held.log))
        {
            let mut held = held.clone();
            held.hints.retain(|hint| matches!(hint, Hint::I2p(_)));
            agreements.push(held);
        }
        self.refresh_from(resolver, &agreements).await;
    }

    async fn refresh_from(&self, resolver: &Resolver, agreements: &[Agreement]) {
        if let Some((refresh, _)) = &self.i2p_refresh {
            agreements.iter().for_each(|held| refresh.settle(&held.log));
        }
        let round = self.node.refresh(resolver, agreements, now_ms()).await;
        let mut newly_on_iroh = false;
        for (raw_log, result) in round {
            let log = crate::settings::hex32(&raw_log);
            match result {
                Ok(got) => {
                    if let Some((refresh, _)) = &self.i2p_refresh
                        && got.content_missing == 0
                    {
                        refresh.settle(&raw_log);
                    }
                    if got.before.is_none() {
                        match got.via {
                            "p2panda" | "noise+tcp" => {
                                newly_on_iroh |= self.iroh_logs.came_over_iroh(raw_log);
                            },
                            _ => self.iroh_logs.did_not_come_over_iroh(&raw_log),
                        }
                    }
                    tracing::info!(%log, head = got.after, added = got.added, pages = got.content, pages_missing = got.content_missing, "held log read");
                },
                Err(error) => {
                    if matches!(self.node.head(&raw_log).await, Ok(None)) {
                        self.iroh_logs.did_not_come_over_iroh(&raw_log);
                    }
                    tracing::warn!(%log, %error, "held log not read");
                },
            }
        }
        if newly_on_iroh
            && let Some((_, overlay)) = &self.iroh
            && let Err(error) =
                own_devices::announce(overlay, &self.agreements, &self.node, &self.iroh_logs).await
        {
            tracing::warn!(%error, "iroh-refreshed logs are not announced");
        }
    }
}

fn spawn_web_tasks(
    tasks: &mut tokio::task::JoinSet<()>,
    web: WebPages,
    node: Rc<HolderNode<RedbBackend>>,
    changed: Rc<Notify>,
    stopped: &watch::Receiver<bool>,
) {
    let gateway = |route| Arc::new(Gateway::new(web.shelf.clone(), route, web.front));
    if let Some((listener, connections)) = web.listener {
        tasks.spawn_local(gateway(Route::Clearnet).serve(listener, connections));
    }
    if let Some(onion) = web.onion {
        tasks.spawn_local(onion.serve(gateway(Route::Onion)));
    }
    if let Some(i2p) = web.i2p {
        tasks.spawn_local(i2p.serve(gateway(Route::I2p), stopped.clone()));
    }
    tasks.spawn_local(restock(node, web.shelf, web.logs, changed));
}

async fn bind_iroh(
    key: &DeviceKeypair,
    settings: &HolderLaneSettings,
    mut policy: HostPolicy,
    agreements: &[Agreement],
    node: &HolderNode<RedbBackend>,
    iroh_logs: &IrohLogs,
    iroh_binds: &AtomicUsize,
) -> Result<(Arc<IrohTransport>, Rc<P2pandaAdapter>, String), String> {
    let text = |error: &dyn std::fmt::Display| error.to_string();
    let mut builder = IrohTransport::builder_for(key).alpns(vec![release_alpn()]);
    if settings.relay_only {
        builder = builder.relay_only();
        policy.mdns = None;
    }
    iroh_binds.fetch_add(1, Ordering::SeqCst);
    let carrier = policy.configure_carrier(builder).bind().await;
    let carrier = Arc::new(carrier.map_err(|e| text(&e))?);
    let overlay = policy.configure_overlay(IrohOverlay::builder().discovery());
    let overlay = overlay.mount(carrier.clone()).await.map_err(|e| text(&e))?;
    for (index, ticket) in settings.peer_tickets.iter().enumerate() {
        if overlay.add_peer_ticket(ticket).await.is_err() {
            tracing::warn!(index, "release holder ignores a peer ticket");
        }
    }
    let overlay = Rc::new(P2pandaAdapter::new(overlay));
    own_devices::announce(&overlay, agreements, node, iroh_logs).await?;
    let ticket = overlay.transport().ticket().await.map_err(|e| text(&e))?;
    Ok((carrier, overlay, ticket))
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

async fn serve_iroh(
    node: Rc<HolderNode<RedbBackend>>,
    carrier: Arc<IrohTransport>,
    overlay: Rc<P2pandaAdapter>,
    agreements: Rc<Vec<Agreement>>,
    iroh_logs: IrohLogs,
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
        let lane = lane.clone();
        let (node, overlay, changed) = (node.clone(), overlay.clone(), changed.clone());
        let service = IrohService {
            logs: iroh_logs.clone(),
            node: node.clone(),
            listed: agreements.clone(),
            inner: node.service(),
            stranger: true,
            announce: Rc::new(Cell::new(false)),
        };
        readers.spawn_local(async move {
            let _slot = slot;
            let (logs, listed) = (service.logs.clone(), service.listed.clone());
            let announce = service.announce.clone();
            if let Err(error) = lane.serve_native(accepted, |_| true, service).await {
                tracing::debug!(%error, "release holder session ended early");
            }
            if announce.get()
                && let Err(error) = own_devices::announce(&overlay, &listed, &node, &logs).await
            {
                tracing::warn!(%error, "iroh-received log is not announced");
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
