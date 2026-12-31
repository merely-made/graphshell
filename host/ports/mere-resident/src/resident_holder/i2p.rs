use std::net::SocketAddr;

use serde::{Deserialize, Serialize};
use tokio::sync::watch;

#[cfg(feature = "i2p")]
mod supervisor;

pub const MISSING_FEATURE: &str = "this build has no I2P; build it with the `i2p` feature";

const fn default_tunnel_length() -> u8 {
    3
}

const fn default_tunnel_count() -> u8 {
    2
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct I2pSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub external_sam: Option<SocketAddr>,
    #[serde(default = "default_tunnel_length")]
    pub tunnel_length: u8,
    #[serde(default = "default_tunnel_count")]
    pub tunnel_count: u8,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub carry_traffic: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub publish_address: bool,
}

impl Default for I2pSettings {
    fn default() -> Self {
        Self {
            external_sam: None,
            tunnel_length: default_tunnel_length(),
            tunnel_count: default_tunnel_count(),
            carry_traffic: false,
            publish_address: false,
        }
    }
}

impl I2pSettings {
    #[must_use]
    pub fn external(sam: SocketAddr) -> Self {
        Self {
            external_sam: Some(sam),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }

    pub fn validate(&self) -> Result<(), String> {
        if !(1..=8).contains(&self.tunnel_length) {
            return Err("I2P tunnel_length must be between 1 and 8".into());
        }
        if !(1..=16).contains(&self.tunnel_count) {
            return Err("I2P tunnel_count must be between 1 and 16".into());
        }
        if let Some(sam) = self.external_sam {
            if !sam.ip().is_loopback() {
                return Err(format!("external I2P SAM bridge {sam} must be on loopback"));
            }
            if self.carry_traffic || self.publish_address {
                return Err(
                    "an external I2P router sets its own transit and address publishing".into(),
                );
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum I2pRouterStateV1 {
    Starting,
    Running {
        sam: SocketAddr,
        restarts: u32,
    },
    BackingOff {
        reason: String,
        retry_ms: u64,
        restarts: u32,
    },
    External {
        sam: SocketAddr,
    },
    Stopped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct I2pEndpointStatusV1 {
    pub address: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ticket: Option<String>,
    pub reachable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HolderI2pStatusV1 {
    pub router: I2pRouterStateV1,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receiving: Option<I2pEndpointStatusV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub web: Option<I2pEndpointStatusV1>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh: Option<String>,
}

#[derive(Clone)]
pub struct HolderI2pStatusHandle {
    router: I2pRouter,
    receiving: Option<(String, String, watch::Receiver<bool>)>,
    web: Option<(String, watch::Receiver<bool>)>,
    refresh: Option<watch::Receiver<Option<String>>>,
}

impl HolderI2pStatusHandle {
    pub(super) fn new(
        router: I2pRouter,
        receiving: Option<(String, String, watch::Receiver<bool>)>,
        web: Option<(String, watch::Receiver<bool>)>,
        refresh: Option<watch::Receiver<Option<String>>>,
    ) -> Self {
        Self {
            router,
            receiving,
            web,
            refresh,
        }
    }

    #[must_use]
    pub fn current(&self) -> HolderI2pStatusV1 {
        HolderI2pStatusV1 {
            router: self.router.state(),
            receiving: self.receiving.as_ref().map(|(address, ticket, reachable)| {
                I2pEndpointStatusV1 {
                    address: address.clone(),
                    ticket: Some(ticket.clone()),
                    reachable: *reachable.borrow(),
                }
            }),
            web: self.web.as_ref().map(|(address, reachable)| I2pEndpointStatusV1 {
                address: address.clone(),
                ticket: None,
                reachable: *reachable.borrow(),
            }),
            refresh: self.refresh.as_ref().and_then(|rx| rx.borrow().clone()),
        }
    }
}

#[cfg(feature = "i2p")]
mod router {
    use std::net::SocketAddr;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, Instant};

    use tokio::sync::{Notify, watch};
    use transport::i2p::{Bridge, I2pSession, Key, TunnelProfile};

    use super::supervisor::run_supervisor;
    use super::{I2pRouterStateV1, I2pSettings};

    pub(crate) const FIRST_SESSION_RETRY: Duration = Duration::from_millis(250);
    pub(crate) const MAX_SESSION_RETRY: Duration = Duration::from_secs(60);
    pub(crate) const HEALTHY_SESSION_RUN: Duration = Duration::from_secs(60);
    const EMBEDDED_SESSION_TIMEOUT: Duration = Duration::from_secs(300);
    const EXTERNAL_SESSION_TIMEOUT: Duration = Duration::from_secs(30);

    struct Inner {
        settings: I2pSettings,
        state_tx: watch::Sender<I2pRouterStateV1>,
        state_rx: watch::Receiver<I2pRouterStateV1>,
        bridge_rx: watch::Receiver<Option<Bridge>>,
        stop_tx: watch::Sender<bool>,
        external_restarts: AtomicU32,
        worker: Mutex<Option<thread::JoinHandle<()>>>,
    }

    #[derive(Clone)]
    pub struct I2pRouter(Arc<Inner>);

    impl I2pRouter {
        pub fn open(storage: PathBuf, settings: &I2pSettings) -> Result<Self, String> {
            settings.validate()?;
            let (stop_tx, stop_rx) = watch::channel(false);
            if let Some(sam) = settings.external_sam {
                let (state_tx, state_rx) = watch::channel(I2pRouterStateV1::External { sam });
                let (_bridge_tx, bridge_rx) = watch::channel(Some(Bridge::new(sam)));
                return Ok(Self(Arc::new(Inner {
                    settings: settings.clone(),
                    state_tx,
                    state_rx,
                    bridge_rx,
                    stop_tx,
                    external_restarts: AtomicU32::new(0),
                    worker: Mutex::new(None),
                })));
            }
            std::fs::create_dir_all(&storage)
                .map_err(|error| format!("could not create {}: {error}", storage.display()))?;
            let (state_tx, state_rx) = watch::channel(I2pRouterStateV1::Starting);
            let (bridge_tx, bridge_rx) = watch::channel(None);
            let supervised_state = state_tx.clone();
            let supervised_settings = settings.clone();
            let worker = thread::Builder::new()
                .name("djinn-i2p-router".into())
                .spawn(move || {
                    run_supervisor(
                        storage,
                        supervised_settings,
                        supervised_state,
                        bridge_tx,
                        stop_rx,
                    );
                })
                .map_err(|error| error.to_string())?;
            Ok(Self(Arc::new(Inner {
                settings: settings.clone(),
                state_tx,
                state_rx,
                bridge_rx,
                stop_tx,
                external_restarts: AtomicU32::new(0),
                worker: Mutex::new(Some(worker)),
            })))
        }

        #[must_use]
        pub fn settings(&self) -> &I2pSettings {
            &self.0.settings
        }

        #[must_use]
        pub fn state(&self) -> I2pRouterStateV1 {
            self.0.state_rx.borrow().clone()
        }

        #[must_use]
        pub fn watch_state(&self) -> watch::Receiver<I2pRouterStateV1> {
            self.0.state_rx.clone()
        }

        pub(crate) fn note_session_closed(&self) {
            if self.0.settings.external_sam.is_some() && !*self.0.stop_tx.borrow() {
                let restarts = self.0.external_restarts.fetch_add(1, Ordering::SeqCst) + 1;
                self.0.state_tx.send_replace(I2pRouterStateV1::BackingOff {
                    reason: "I2P SAM session closed".into(),
                    retry_ms: FIRST_SESSION_RETRY.as_millis() as u64,
                    restarts,
                });
            }
        }

        pub(crate) fn spawn_transient_warmer(
            &self,
            mut stopped: watch::Receiver<bool>,
        ) -> TransientWarmer {
            let slot: Arc<Mutex<Option<I2pSession>>> = Arc::new(Mutex::new(None));
            let invalidate = Arc::new(Notify::new());
            let (ready_tx, ready_rx) = watch::channel(0u64);
            let router = self.clone();
            let slot_bg = slot.clone();
            let invalidate_bg = invalidate.clone();
            tokio::spawn(async move {
                let mut wait = FIRST_SESSION_RETRY;
                let mut epoch = 0u64;
                loop {
                    if *stopped.borrow() || *router.0.stop_tx.borrow() {
                        return;
                    }
                    let Some(session) = router
                        .acquire_session(Key::Transient, false, &mut stopped)
                        .await
                    else {
                        return;
                    };
                    let opened_at = Instant::now();
                    *slot_bg
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(session.clone());
                    epoch = epoch.wrapping_add(1);
                    let _ = ready_tx.send(epoch);
                    tokio::select! {
                        _ = stopped.wait_for(|stop| *stop) => return,
                        () = session.closed() => {},
                        () = invalidate_bg.notified() => {},
                    }
                    *slot_bg
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
                    if *stopped.borrow() || *router.0.stop_tx.borrow() {
                        return;
                    }
                    if !session.is_alive() {
                        router.note_session_closed();
                    }
                    if opened_at.elapsed() >= HEALTHY_SESSION_RUN {
                        wait = FIRST_SESSION_RETRY;
                    }
                    tokio::select! {
                        _ = stopped.wait_for(|stop| *stop) => return,
                        () = tokio::time::sleep(wait) => {},
                    }
                    wait = (wait * 2).min(MAX_SESSION_RETRY);
                }
            });
            TransientWarmer {
                slot,
                invalidate,
                ready_rx,
            }
        }

        pub(crate) async fn acquire_session(
            &self,
            key: Key,
            publish: bool,
            stopped: &mut watch::Receiver<bool>,
        ) -> Option<I2pSession> {
            let profile = TunnelProfile::new(
                self.0.settings.tunnel_length,
                self.0.settings.tunnel_length,
                self.0.settings.tunnel_count,
                publish,
            )
            .ok()?;
            let session_timeout = match self.0.settings.external_sam {
                Some(_) => EXTERNAL_SESSION_TIMEOUT,
                None => EMBEDDED_SESSION_TIMEOUT,
            };
            let mut bridge_rx = self.0.bridge_rx.clone();
            let mut retry = FIRST_SESSION_RETRY;
            loop {
                if *stopped.borrow() || *self.0.stop_tx.borrow() {
                    return None;
                }
                let current = *bridge_rx.borrow_and_update();
                let bridge = match current {
                    Some(bridge) => bridge,
                    None => {
                        tokio::select! {
                            _ = stopped.wait_for(|stop| *stop) => return None,
                            changed = bridge_rx.changed() => {
                                changed.ok()?;
                                continue;
                            },
                        }
                    },
                };
                let created = tokio::select! {
                    _ = stopped.wait_for(|stop| *stop) => return None,
                    made = I2pSession::create(bridge, key.clone(), profile, session_timeout) => made,
                };
                match created {
                    Ok(session) => {
                        if let Some(sam) = self.0.settings.external_sam {
                            self.0
                                .state_tx
                                .send_replace(I2pRouterStateV1::External { sam });
                        }
                        return Some(session);
                    },
                    Err(error) => {
                        self.record_external_backoff(error.to_string(), retry);
                        tokio::select! {
                            _ = stopped.wait_for(|stop| *stop) => return None,
                            () = tokio::time::sleep(retry) => {},
                        }
                        retry = (retry * 2).min(MAX_SESSION_RETRY);
                    },
                }
            }
        }

        fn record_external_backoff(&self, reason: String, retry: Duration) {
            let Some(_sam): Option<SocketAddr> = self.0.settings.external_sam else {
                return;
            };
            let restarts = self.0.external_restarts.fetch_add(1, Ordering::SeqCst) + 1;
            self.0.state_tx.send_replace(I2pRouterStateV1::BackingOff {
                reason,
                retry_ms: retry.as_millis() as u64,
                restarts,
            });
        }

        pub async fn shutdown(&self) -> Result<(), String> {
            let _ = self.0.stop_tx.send(true);
            let worker = self
                .0
                .worker
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            let Some(worker) = worker else {
                self.0.state_tx.send_replace(I2pRouterStateV1::Stopped);
                return Ok(());
            };
            tokio::task::spawn_blocking(move || worker.join())
                .await
                .map_err(|error| error.to_string())?
                .map_err(|_| "the embedded I2P router panicked".to_string())
        }
    }

    #[derive(Clone)]
    pub(crate) struct TransientWarmer {
        slot: Arc<Mutex<Option<I2pSession>>>,
        invalidate: Arc<Notify>,
        ready_rx: watch::Receiver<u64>,
    }

    impl TransientWarmer {
        pub fn current(&self) -> Option<I2pSession> {
            let mut guard = self
                .slot
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(session) = guard.as_ref() {
                if session.is_alive() {
                    return Some(session.clone());
                }
                *guard = None;
                self.invalidate.notify_one();
            }
            None
        }

        pub fn drop_session(&self) {
            *self
                .slot
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            self.invalidate.notify_one();
        }

        pub fn watch_ready(&self) -> watch::Receiver<u64> {
            self.ready_rx.clone()
        }
    }
}

#[cfg(not(feature = "i2p"))]
mod router {
    use std::convert::Infallible;
    use std::path::PathBuf;

    use tokio::sync::watch;

    use super::{I2pRouterStateV1, I2pSettings, MISSING_FEATURE};

    #[derive(Clone)]
    pub struct I2pRouter(Infallible);

    impl I2pRouter {
        pub fn open(_storage: PathBuf, settings: &I2pSettings) -> Result<Self, String> {
            settings.validate()?;
            Err(MISSING_FEATURE.into())
        }

        #[must_use]
        pub fn settings(&self) -> &I2pSettings {
            match self.0 {}
        }

        #[must_use]
        pub fn state(&self) -> I2pRouterStateV1 {
            match self.0 {}
        }

        #[must_use]
        pub fn watch_state(&self) -> watch::Receiver<I2pRouterStateV1> {
            match self.0 {}
        }

        pub async fn shutdown(&self) -> Result<(), String> {
            match self.0 {}
        }
    }
}

pub use router::*;
