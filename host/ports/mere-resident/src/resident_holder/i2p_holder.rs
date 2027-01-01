#[cfg(feature = "i2p")]
mod enabled {
    use std::path::Path;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::time::Instant;

    use muniment::{MemoryBackend, RedbBackend};
    use murm_holder::HolderNode;
    use murm_resolve::release_alpn;
    use murm_sync::sync_lane::SyncLane;
    use personae::{Ed25519Keypair, UnassociatedKeypair};
    use release_gateway::Gateway;
    use tokio::sync::{Notify, Semaphore, watch};
    use transport::Transport;
    use transport::i2p::{I2pSession, Key, anonymous_i2p_key};
    use transport::i2p_transport::I2pTransport;
    use transport::security::SetupLimits;
    use zeroize::Zeroize;

    use super::super::i2p::{
        FIRST_SESSION_RETRY, HEALTHY_SESSION_RUN, I2pRouter, MAX_SESSION_RETRY,
    };
    use super::super::i2p_keys::{RECEIVING_KEY_FILE, WEB_KEY_FILE, load_or_create_key};
    use super::super::iroh_logs::{I2pService, IrohLogs};
    use super::super::{ACCEPT_RETRY, MAX_READERS};

    const WEB_CONNECTIONS: usize = 128;

    pub(in crate::resident_holder) struct I2pReceiving {
        router: I2pRouter,
        key: UnassociatedKeypair,
        signer: Arc<Ed25519Keypair>,
        address: String,
        ticket: String,
        reachable_tx: watch::Sender<bool>,
        reachable_rx: watch::Receiver<bool>,
    }

    impl I2pReceiving {
        pub fn open(root: &Path, router: I2pRouter) -> Result<Self, String> {
            let key = load_or_create_key(root, RECEIVING_KEY_FILE)?;
            let address = anonymous_i2p_key(&key).destination().b32();
            let mut seed = key.to_seed();
            let signer = Arc::new(Ed25519Keypair::from_seed(seed));
            seed.zeroize();
            let peer = crate::settings::hex32(&signer.public_key().to_bytes());
            let ticket = format!("mi2p1.{peer}.{address}");
            let (reachable_tx, reachable_rx) = watch::channel(false);
            Ok(Self {
                router,
                key,
                signer,
                address,
                ticket,
                reachable_tx,
                reachable_rx,
            })
        }

        pub fn ticket(&self) -> String {
            self.ticket.clone()
        }

        pub fn status_parts(&self) -> (String, String, watch::Receiver<bool>) {
            (
                self.address.clone(),
                self.ticket.clone(),
                self.reachable_rx.clone(),
            )
        }

        pub async fn serve(
            self,
            node: Rc<HolderNode<RedbBackend>>,
            logs: IrohLogs,
            changed: Rc<Notify>,
            mut stopped: watch::Receiver<bool>,
        ) {
            let lane = Rc::new(SyncLane::new(
                release_alpn(),
                MAX_READERS,
                SetupLimits::default(),
            ));
            let mut wait = FIRST_SESSION_RETRY;
            loop {
                if *stopped.borrow() {
                    return;
                }
                let key = Key::Persistent(anonymous_i2p_key(&self.key));
                let Some(session) = self.router.acquire_session(key, true, &mut stopped).await
                else {
                    return;
                };
                let opened_at = Instant::now();
                let transport = Arc::new(I2pTransport::new(
                    session.clone(),
                    &self.key,
                    vec![release_alpn()],
                ));
                self.reachable_tx.send_replace(true);
                serve_session(
                    &session,
                    &transport,
                    &self.signer,
                    &lane,
                    (&node, &logs),
                    &changed,
                    &mut stopped,
                )
                .await;
                self.reachable_tx.send_replace(false);
                if *stopped.borrow() {
                    return;
                }
                self.router.note_session_closed();
                if opened_at.elapsed() >= HEALTHY_SESSION_RUN {
                    wait = FIRST_SESSION_RETRY;
                }
                tokio::select! {
                    _ = stopped.wait_for(|stop| *stop) => return,
                    () = tokio::time::sleep(wait) => {},
                }
                wait = (wait * 2).min(MAX_SESSION_RETRY);
            }
        }
    }

    async fn serve_session(
        session: &I2pSession,
        transport: &Arc<I2pTransport>,
        signer: &Arc<Ed25519Keypair>,
        lane: &Rc<SyncLane>,
        (node, logs): (&Rc<HolderNode<RedbBackend>>, &IrohLogs),
        changed: &Rc<Notify>,
        stopped: &mut watch::Receiver<bool>,
    ) {
        let slots = Arc::new(Semaphore::new(MAX_READERS));
        let mut readers = tokio::task::JoinSet::new();
        loop {
            while readers.try_join_next().is_some() {}
            let Ok(slot) = slots.clone().acquire_owned().await else {
                return;
            };
            let accepted = tokio::select! {
                _ = stopped.wait_for(|stop| *stop) => return,
                () = session.closed() => return,
                accepted = transport.accept(release_alpn()) => accepted,
            };
            let accepted = match accepted {
                Ok(accepted) => accepted,
                Err(_) if !session.is_alive() => return,
                Err(_) => {
                    tracing::warn!("release holder could not accept an I2P reader");
                    tokio::time::sleep(ACCEPT_RETRY).await;
                    continue;
                },
            };
            let lane = lane.clone();
            let signer = signer.clone();
            let service = I2pService {
                logs: logs.clone(),
                node: node.clone(),
                inner: node.service().with_signer(signer.clone()),
            };
            let changed = changed.clone();
            readers.spawn_local(async move {
                let _slot = slot;
                if lane
                    .serve_noise_accepted(&signer, accepted, |_| true, service)
                    .await
                    .is_err()
                {
                    tracing::debug!("release holder I2P session ended early");
                }
                changed.notify_one();
            });
        }
    }

    pub(in crate::resident_holder) struct I2pWeb {
        router: I2pRouter,
        key: UnassociatedKeypair,
        address: String,
        reachable_tx: watch::Sender<bool>,
        reachable_rx: watch::Receiver<bool>,
    }

    impl I2pWeb {
        pub fn open(root: &Path, router: I2pRouter) -> Result<Self, String> {
            let key = load_or_create_key(root, WEB_KEY_FILE)?;
            let address = anonymous_i2p_key(&key).destination().b32();
            let (reachable_tx, reachable_rx) = watch::channel(false);
            Ok(Self {
                router,
                key,
                address,
                reachable_tx,
                reachable_rx,
            })
        }

        pub fn address(&self) -> String {
            self.address.clone()
        }

        pub fn status_parts(&self) -> (String, watch::Receiver<bool>) {
            (self.address.clone(), self.reachable_rx.clone())
        }

        pub async fn serve(
            self,
            gateway: Arc<Gateway<MemoryBackend>>,
            mut stopped: watch::Receiver<bool>,
        ) {
            let mut wait = FIRST_SESSION_RETRY;
            loop {
                if *stopped.borrow() {
                    return;
                }
                let key = Key::Persistent(anonymous_i2p_key(&self.key));
                let Some(session) = self.router.acquire_session(key, true, &mut stopped).await
                else {
                    return;
                };
                let opened_at = Instant::now();
                self.reachable_tx.send_replace(true);
                tracing::info!("release pages reachable over I2P");
                answer_web(&session, &gateway, &mut stopped).await;
                self.reachable_tx.send_replace(false);
                if *stopped.borrow() {
                    return;
                }
                self.router.note_session_closed();
                tracing::warn!("release pages left I2P; waiting for router");
                if opened_at.elapsed() >= HEALTHY_SESSION_RUN {
                    wait = FIRST_SESSION_RETRY;
                }
                tokio::select! {
                    _ = stopped.wait_for(|stop| *stop) => return,
                    () = tokio::time::sleep(wait) => {},
                }
                wait = (wait * 2).min(MAX_SESSION_RETRY);
            }
        }
    }

    async fn answer_web(
        session: &I2pSession,
        gateway: &Arc<Gateway<MemoryBackend>>,
        stopped: &mut watch::Receiver<bool>,
    ) {
        let slots = Arc::new(Semaphore::new(WEB_CONNECTIONS));
        let mut open = tokio::task::JoinSet::new();
        loop {
            while open.try_join_next().is_some() {}
            let Ok(slot) = slots.clone().acquire_owned().await else {
                return;
            };
            let accepted = tokio::select! {
                _ = stopped.wait_for(|stop| *stop) => return,
                () = session.closed() => return,
                accepted = session.accept() => accepted,
            };
            let Ok(stream) = accepted else {
                return;
            };
            let gateway = gateway.clone();
            open.spawn(async move {
                let _slot = slot;
                gateway.connection(stream).await;
            });
        }
    }
}

#[cfg(not(feature = "i2p"))]
mod enabled {
    use std::convert::Infallible;
    use std::path::Path;
    use std::rc::Rc;
    use std::sync::Arc;

    use muniment::{MemoryBackend, RedbBackend};
    use murm_holder::HolderNode;
    use release_gateway::Gateway;
    use tokio::sync::{Notify, watch};

    use super::super::i2p::{I2pRouter, MISSING_FEATURE};
    use super::super::iroh_logs::IrohLogs;

    pub(in crate::resident_holder) struct I2pReceiving(Infallible);

    impl I2pReceiving {
        pub fn open(_root: &Path, _router: I2pRouter) -> Result<Self, String> {
            Err(MISSING_FEATURE.into())
        }

        pub fn ticket(&self) -> String {
            match self.0 {}
        }

        pub fn status_parts(&self) -> (String, String, watch::Receiver<bool>) {
            match self.0 {}
        }

        pub async fn serve(
            self,
            _node: Rc<HolderNode<RedbBackend>>,
            _logs: IrohLogs,
            _changed: Rc<Notify>,
            _stopped: watch::Receiver<bool>,
        ) {
            match self.0 {}
        }
    }

    pub(in crate::resident_holder) struct I2pWeb(Infallible);

    impl I2pWeb {
        pub fn open(_root: &Path, _router: I2pRouter) -> Result<Self, String> {
            Err(MISSING_FEATURE.into())
        }

        pub fn address(&self) -> String {
            match self.0 {}
        }

        pub fn status_parts(&self) -> (String, watch::Receiver<bool>) {
            match self.0 {}
        }

        pub async fn serve(
            self,
            _gateway: Arc<Gateway<MemoryBackend>>,
            _stopped: watch::Receiver<bool>,
        ) {
            match self.0 {}
        }
    }
}

pub(super) use enabled::{I2pReceiving, I2pWeb};
