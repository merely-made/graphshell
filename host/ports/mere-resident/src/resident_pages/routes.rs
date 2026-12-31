use std::collections::BTreeMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use muniment::MemoryBackend;
use release_gateway::{Gateway, Route, Shelf};
use site_model::published_pages::{
    OfferedRouteV1, PageRouteName, PublishedPageAddressV1, ROUTE_I2P, ROUTE_TOR,
};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{Semaphore, watch};

use super::{I2pOpener, MISSING_TOR_FEATURE};
use crate::resident_holder::MISSING_I2P_FEATURE;

const WEB_CONNECTIONS: usize = 128;

pub trait AsyncStream: AsyncRead + AsyncWrite + Unpin + Send + 'static {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + 'static> AsyncStream for T {}

pub type BoxedStream = Box<dyn AsyncStream>;
type AcceptFuture<'a> = Pin<Box<dyn Future<Output = Result<BoxedStream, String>> + Send + 'a>>;

pub trait TorWebHandle: Send + Sync {
    fn address(&self) -> String;
    fn reachable(&self) -> bool;
    fn accept(&self) -> AcceptFuture<'_>;
}

pub trait TorProvider: Send + Sync {
    fn launch_web(&self, name: &str) -> Result<Box<dyn TorWebHandle>, String>;
    fn remove_service(&self, name: &str) -> Result<(), String>;
}

#[cfg(feature = "tor")]
mod embedded_tor {
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex, PoisonError};

    use murm_tor::{EmbeddedTor, WebOnion};

    use super::{AcceptFuture, BoxedStream, TorProvider, TorWebHandle};

    struct RealOnion {
        web: Arc<WebOnion>,
        address: String,
    }

    impl TorWebHandle for RealOnion {
        fn address(&self) -> String {
            self.address.clone()
        }

        fn reachable(&self) -> bool {
            self.web.reachable()
        }

        fn accept(&self) -> AcceptFuture<'_> {
            let web = Arc::clone(&self.web);
            Box::pin(async move {
                let stream = web.accept().await.map_err(|error| error.to_string())?;
                Ok(Box::new(stream) as BoxedStream)
            })
        }
    }

    pub struct EmbeddedTorProvider {
        root: PathBuf,
        tor: Mutex<Option<EmbeddedTor>>,
    }

    impl EmbeddedTorProvider {
        pub fn new(root: PathBuf) -> Self {
            Self {
                root,
                tor: Mutex::new(None),
            }
        }

        fn ensure(&self) -> Result<EmbeddedTor, String> {
            let mut guard = self.tor.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(existing) = guard.as_ref() {
                return Ok(existing.clone());
            }
            let opened =
                EmbeddedTor::open(&self.root).map_err(|error| error.to_string())?;
            *guard = Some(opened.clone());
            Ok(opened)
        }
    }

    impl TorProvider for EmbeddedTorProvider {
        fn launch_web(&self, name: &str) -> Result<Box<dyn TorWebHandle>, String> {
            let tor = self.ensure()?;
            let web = tor.web(name).map_err(|error| error.to_string())?;
            let address = web.address().map_err(|error| error.to_string())?;
            Ok(Box::new(RealOnion {
                web: Arc::new(web),
                address,
            }))
        }

        fn remove_service(&self, name: &str) -> Result<(), String> {
            let tor = self.ensure()?;
            tor.remove_service(name).map_err(|error| error.to_string())
        }
    }
}

#[cfg(feature = "tor")]
pub(super) fn default_tor_provider(root: PathBuf) -> Option<Arc<dyn TorProvider>> {
    Some(Arc::new(embedded_tor::EmbeddedTorProvider::new(root)))
}

#[cfg(not(feature = "tor"))]
pub(super) fn default_tor_provider(_root: PathBuf) -> Option<Arc<dyn TorProvider>> {
    None
}

pub(super) fn offered_routes(
    tor: Option<&Arc<dyn TorProvider>>,
    i2p: Option<&I2pOpener>,
) -> Vec<OfferedRouteV1> {
    let tor_offer = match tor {
        Some(_) => OfferedRouteV1::available(PageRouteName::tor()),
        None => OfferedRouteV1::unavailable(PageRouteName::tor(), MISSING_TOR_FEATURE),
    };
    let i2p_offer = match i2p {
        Some(_) if cfg!(feature = "i2p") => OfferedRouteV1::available(PageRouteName::i2p()),
        _ => OfferedRouteV1::unavailable(PageRouteName::i2p(), MISSING_I2P_FEATURE),
    };
    vec![tor_offer, i2p_offer]
}

pub(super) fn page_url(host: &str, log: [u8; 32], shared_address: bool) -> String {
    if shared_address {
        format!("http://{host}/{}/", crate::settings::hex32(&log))
    } else {
        format!("http://{host}/")
    }
}

pub(super) struct ActiveRoute {
    pub route: PageRouteName,
    pub host: String,
    reachable_fn: Arc<dyn Fn() -> bool + Send + Sync>,
    problem_rx: watch::Receiver<Option<String>>,
    stop_tx: watch::Sender<bool>,
    task: tokio::task::JoinHandle<()>,
}

impl ActiveRoute {
    pub fn address_status(&self, log: [u8; 32], shared_address: bool) -> PublishedPageAddressV1 {
        let problem = self.problem_rx.borrow().clone();
        let reachable = problem.is_none() && (self.reachable_fn)();
        PublishedPageAddressV1 {
            route: self.route.clone(),
            host: self.host.clone(),
            url: page_url(&self.host, log, shared_address),
            reachable,
            problem,
        }
    }

    pub async fn stop(self) {
        let _ = self.stop_tx.send(true);
        self.task.abort();
        let _ = self.task.await;
    }
}

pub(super) fn spawn_tor_route(
    tor: &Arc<dyn TorProvider>,
    onion_name: &str,
    shelf: Arc<Shelf<MemoryBackend>>,
    front: Option<[u8; 32]>,
) -> Result<ActiveRoute, String> {
    let handle = tor.launch_web(onion_name)?;
    let host = handle.address();
    let handle: Arc<dyn TorWebHandle> = Arc::from(handle);
    let reachable_handle = Arc::clone(&handle);
    let reachable_fn: Arc<dyn Fn() -> bool + Send + Sync> =
        Arc::new(move || reachable_handle.reachable());
    let (problem_tx, problem_rx) = watch::channel(None);
    let (stop_tx, mut stop_rx) = watch::channel(false);
    let gateway = Arc::new(Gateway::new(shelf, Route::Onion, front));
    let task = tokio::spawn(async move {
        let slots = Arc::new(Semaphore::new(WEB_CONNECTIONS));
        let mut open = tokio::task::JoinSet::new();
        loop {
            while open.try_join_next().is_some() {}
            let Ok(slot) = slots.clone().acquire_owned().await else {
                return;
            };
            let accepted = tokio::select! {
                _ = stop_rx.wait_for(|stop| *stop) => return,
                accepted = handle.accept() => accepted,
            };
            match accepted {
                Ok(stream) => {
                    let gateway = Arc::clone(&gateway);
                    open.spawn(async move {
                        let _slot = slot;
                        gateway.connection(stream).await;
                    });
                }
                Err(error) => {
                    if !*stop_rx.borrow() {
                        problem_tx.send_replace(Some(error));
                    }
                    return;
                }
            }
        }
    });
    Ok(ActiveRoute {
        route: PageRouteName::tor(),
        host,
        reachable_fn,
        problem_rx,
        stop_tx,
        task,
    })
}

#[cfg(feature = "i2p")]
pub(super) fn spawn_i2p_route(
    opener: &I2pOpener,
    key_root: &Path,
    shelf: Arc<Shelf<MemoryBackend>>,
    front: Option<[u8; 32]>,
) -> Result<ActiveRoute, String> {
    use crate::resident_holder::i2p_keys::{WEB_KEY_FILE, load_or_create_key};
    use transport::i2p::{Key, anonymous_i2p_key};

    let router = opener()?;
    let key = load_or_create_key(key_root, WEB_KEY_FILE)?;
    let host = anonymous_i2p_key(&key).destination().b32();
    let (reachable_tx, reachable_rx) = watch::channel(false);
    let reachable_fn: Arc<dyn Fn() -> bool + Send + Sync> =
        Arc::new(move || *reachable_rx.borrow());
    let (problem_tx, problem_rx) = watch::channel(None);
    let (stop_tx, mut stop_rx) = watch::channel(false);
    let gateway = Arc::new(Gateway::new(shelf, Route::I2p, front));
    let task = tokio::spawn(async move {
        loop {
            if *stop_rx.borrow() {
                return;
            }
            let persistent = Key::Persistent(anonymous_i2p_key(&key));
            let Some(session) = router
                .acquire_session(persistent, true, &mut stop_rx)
                .await
            else {
                if !*stop_rx.borrow() {
                    problem_tx.send_replace(Some("I2P router stopped".into()));
                }
                return;
            };
            problem_tx.send_replace(None);
            reachable_tx.send_replace(true);
            let slots = Arc::new(Semaphore::new(WEB_CONNECTIONS));
            let mut open = tokio::task::JoinSet::new();
            loop {
                while open.try_join_next().is_some() {}
                let Ok(slot) = slots.clone().acquire_owned().await else {
                    break;
                };
                let accepted = tokio::select! {
                    _ = stop_rx.wait_for(|stop| *stop) => break,
                    () = session.closed() => break,
                    accepted = session.accept() => accepted,
                };
                let Ok(stream) = accepted else {
                    break;
                };
                let gateway = Arc::clone(&gateway);
                open.spawn(async move {
                    let _slot = slot;
                    gateway.connection(stream).await;
                });
            }
            reachable_tx.send_replace(false);
            if *stop_rx.borrow() {
                return;
            }
            router.note_session_closed();
            problem_tx.send_replace(Some("waiting for I2P router tunnels".into()));
            tokio::select! {
                _ = stop_rx.wait_for(|stop| *stop) => return,
                () = tokio::time::sleep(Duration::from_millis(200)) => {},
            }
        }
    });
    Ok(ActiveRoute {
        route: PageRouteName::i2p(),
        host,
        reachable_fn,
        problem_rx,
        stop_tx,
        task,
    })
}

#[cfg(not(feature = "i2p"))]
pub(super) fn spawn_i2p_route(
    _opener: &I2pOpener,
    _key_root: &Path,
    _shelf: Arc<Shelf<MemoryBackend>>,
    _front: Option<[u8; 32]>,
) -> Result<ActiveRoute, String> {
    Err(MISSING_I2P_FEATURE.into())
}

pub(super) fn start_requested_routes(
    routes: &[PageRouteName],
    onion_name: &str,
    i2p_key_root: &Path,
    shelf: &Arc<Shelf<MemoryBackend>>,
    front: Option<[u8; 32]>,
    tor: Option<&Arc<dyn TorProvider>>,
    i2p: Option<&I2pOpener>,
) -> (BTreeMap<PageRouteName, ActiveRoute>, Vec<String>) {
    let mut started = BTreeMap::new();
    let mut problems = Vec::new();
    for route in routes {
        let outcome = match route.as_str() {
            ROUTE_TOR => match tor {
                Some(provider) => spawn_tor_route(provider, onion_name, Arc::clone(shelf), front),
                None => Err(MISSING_TOR_FEATURE.into()),
            },
            ROUTE_I2P => match i2p {
                Some(opener) => spawn_i2p_route(opener, i2p_key_root, Arc::clone(shelf), front),
                None => Err(MISSING_I2P_FEATURE.into()),
            },
            other => Err(format!("route '{other}' is not available in this build")),
        };
        match outcome {
            Ok(active) => {
                started.insert(route.clone(), active);
            }
            Err(problem) => {
                problems.push(format!("{}: {problem}", route.label()));
            }
        }
    }
    (started, problems)
}

#[cfg(any(test, feature = "test-fixtures"))]
mod fixture {
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex, PoisonError};

    use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
    use tokio::sync::mpsc;

    use super::{AcceptFuture, BoxedStream, TorProvider, TorWebHandle};

    const BASE32: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

    struct LiveEntry {
        tx: mpsc::Sender<DuplexStream>,
        reachable: Arc<AtomicBool>,
    }

    struct SharedState {
        default_reachable: bool,
        fail_launch: Option<String>,
        live: BTreeMap<String, LiveEntry>,
    }

    #[derive(Clone)]
    pub struct TorFixture {
        keys_root: PathBuf,
        state: Arc<Mutex<SharedState>>,
    }

    impl TorFixture {
        pub fn new(keys_root: PathBuf) -> Self {
            Self {
                keys_root,
                state: Arc::new(Mutex::new(SharedState {
                    default_reachable: true,
                    fail_launch: None,
                    live: BTreeMap::new(),
                })),
            }
        }

        pub fn provider(&self) -> Arc<dyn TorProvider> {
            Arc::new(self.clone())
        }

        pub fn set_default_reachable(&self, reachable: bool) {
            self.state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .default_reachable = reachable;
        }

        pub fn set_fail_launch(&self, reason: Option<String>) {
            self.state
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .fail_launch = reason;
        }

        pub fn set_reachable(&self, onion: &str, reachable: bool) -> bool {
            let guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(entry) = guard.live.get(onion) {
                entry.reachable.store(reachable, Ordering::SeqCst);
                true
            } else {
                false
            }
        }

        pub fn has_key(&self, name: &str) -> bool {
            self.keys_root.join(format!("{name}.key")).is_file()
        }

        pub async fn get(&self, onion: &str, path: &str) -> Result<String, String> {
            let first = self.get_once(onion, path).await?;
            if first.starts_with("HTTP/1.1 307")
                && let Some(target) = super::redirect_location(&first)
            {
                return self.get_once(onion, target).await;
            }
            Ok(first)
        }

        async fn get_once(&self, onion: &str, path: &str) -> Result<String, String> {
            let tx = {
                let guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
                let entry = guard
                    .live
                    .get(onion)
                    .ok_or_else(|| format!("onion {onion} is not running"))?;
                if !entry.reachable.load(Ordering::SeqCst) {
                    return Err(format!("onion {onion} is not yet reachable"));
                }
                entry.tx.clone()
            };
            let (mut client, server) = tokio::io::duplex(64 * 1024);
            tx.send(server)
                .await
                .map_err(|_| format!("onion {onion} closed"))?;
            let req =
                format!("GET {path} HTTP/1.1\r\nhost: {onion}\r\nconnection: close\r\n\r\n");
            client
                .write_all(req.as_bytes())
                .await
                .map_err(|error| error.to_string())?;
            client.flush().await.map_err(|error| error.to_string())?;
            let mut raw = Vec::new();
            client
                .read_to_end(&mut raw)
                .await
                .map_err(|error| error.to_string())?;
            String::from_utf8(raw).map_err(|error| error.to_string())
        }

        fn load_or_create_onion(&self, name: &str) -> Result<String, String> {
            if name.is_empty()
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            {
                return Err(format!("invalid onion service nickname '{name}'"));
            }
            std::fs::create_dir_all(&self.keys_root).map_err(|error| error.to_string())?;
            let path = self.keys_root.join(format!("{name}.key"));
            let seed = if path.is_file() {
                let bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
                if bytes.len() != 35 {
                    return Err("corrupt fixture onion key".into());
                }
                bytes
            } else {
                let mut bytes = vec![0u8; 35];
                getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
                std::fs::write(&path, &bytes).map_err(|error| error.to_string())?;
                bytes
            };
            let mut host = String::with_capacity(62);
            for byte in &seed {
                host.push(BASE32[(byte & 0x1f) as usize] as char);
            }
            while host.len() < 56 {
                host.push('a');
            }
            host.truncate(56);
            host.push_str(".onion");
            Ok(host)
        }
    }

    struct FixtureHandle {
        address: String,
        reachable: Arc<AtomicBool>,
        rx: tokio::sync::Mutex<mpsc::Receiver<DuplexStream>>,
        state: Arc<Mutex<SharedState>>,
    }

    impl Drop for FixtureHandle {
        fn drop(&mut self) {
            let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            guard.live.remove(&self.address);
        }
    }

    impl TorWebHandle for FixtureHandle {
        fn address(&self) -> String {
            self.address.clone()
        }

        fn reachable(&self) -> bool {
            self.reachable.load(Ordering::SeqCst)
        }

        fn accept(&self) -> AcceptFuture<'_> {
            Box::pin(async move {
                let mut rx = self.rx.lock().await;
                let stream = rx
                    .recv()
                    .await
                    .ok_or_else(|| "fixture onion service closed".to_string())?;
                Ok(Box::new(stream) as BoxedStream)
            })
        }
    }

    impl TorProvider for TorFixture {
        fn launch_web(&self, name: &str) -> Result<Box<dyn TorWebHandle>, String> {
            {
                let guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(reason) = &guard.fail_launch {
                    return Err(reason.clone());
                }
            }
            let address = self.load_or_create_onion(name)?;
            let (tx, rx) = mpsc::channel(64);
            let mut guard = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let reachable = Arc::new(AtomicBool::new(guard.default_reachable));
            guard.live.insert(
                address.clone(),
                LiveEntry {
                    tx,
                    reachable: Arc::clone(&reachable),
                },
            );
            Ok(Box::new(FixtureHandle {
                address,
                reachable,
                rx: tokio::sync::Mutex::new(rx),
                state: Arc::clone(&self.state),
            }))
        }

        fn remove_service(&self, name: &str) -> Result<(), String> {
            let path = self.keys_root.join(format!("{name}.key"));
            match std::fs::remove_file(path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error.to_string()),
            }
        }
    }
}

#[cfg(any(test, feature = "test-fixtures"))]
fn redirect_location(response: &str) -> Option<&str> {
    let headers = response.split_once("\r\n\r\n").map_or(response, |(h, _)| h);
    headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim()
            .eq_ignore_ascii_case("location")
            .then(|| value.trim())
            .filter(|loc| loc.starts_with('/'))
    })
}

#[cfg(any(test, feature = "test-fixtures"))]
pub use fixture::TorFixture;
