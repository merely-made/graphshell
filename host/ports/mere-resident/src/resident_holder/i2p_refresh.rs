#[cfg(feature = "i2p")]
mod enabled {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};
    use std::rc::Rc;
    use std::time::Duration;

    use murm_resolve::{
        Ask, Carrier, Hint, Local, NOT_HELD, Pull, PullError, Route, TransportAdapter, i2p_adapter,
    };
    use murm_sync::sync_lane::SyncLaneError;
    use murm_sync::{StreamSyncError, StreamSyncOutcome};
    use personae::{Ed25519Keypair, UnassociatedKeypair};
    use tokio::sync::watch;
    use transport::hidden_transport::parse_ticket;
    use transport::i2p::I2pSession;
    use transport::i2p_transport::I2pTransport;
    use zeroize::Zeroize;

    use super::super::i2p::{I2pRouter, TransientWarmer};
    use super::super::iroh_logs::IrohLogs;
    use super::super::waits::{HolderWaits, Turn, next_session, until_a_turn};

    type Key = [u8; 32];
    type Adapter = Rc<TransportAdapter<I2pTransport>>;

    /// Reads logs from the holders their `i2p:` hints name, and knows which to try again.
    #[derive(Clone)]
    pub(in crate::resident_holder) struct I2pRefresh(Rc<Inner>);

    struct Inner {
        warmer: TransientWarmer,
        connect: Duration,
        status: watch::Sender<Option<String>>,
        logs: IrohLogs,
        waits: RefCell<HolderWaits>,
        /// Logs not read yet, with the holders that may still give them before the next round.
        unread: RefCell<BTreeMap<Key, BTreeSet<Key>>>,
        cached: RefCell<Option<(u64, Adapter)>>,
    }

    fn not_held(error: &PullError) -> bool {
        matches!(
            error,
            PullError::Lane(SyncLaneError::Sync(StreamSyncError::Protocol(told))) if told == NOT_HELD
        )
    }

    impl I2pRefresh {
        pub fn new(
            router: &I2pRouter,
            stopped: watch::Receiver<bool>,
            every: Duration,
            logs: IrohLogs,
        ) -> (Self, watch::Receiver<Option<String>>) {
            let times = router.times();
            let (status, told) = watch::channel(None);
            let refresh = Self(Rc::new(Inner {
                warmer: router.spawn_transient_warmer(stopped),
                connect: times.connect,
                status,
                logs,
                waits: RefCell::new(HolderWaits::new(
                    times.first_retry,
                    times.last_retry.min(every),
                )),
                unread: RefCell::default(),
                cached: RefCell::default(),
            }));
            (refresh, told)
        }

        /// Leaves a log until its next round: it was read, or is about to be.
        pub fn settle(&self, log: &Key) {
            self.0.unread.borrow_mut().remove(log);
        }

        /// Waits until logs left unread can be tried again, and names them.
        pub async fn retry(&self) -> Vec<Key> {
            let warmer = &self.0.warmer;
            let turn = until_a_turn(
                || self.turns().into_iter().map(|(_, turn)| turn).collect(),
                Some(warmer.watch_ready()),
                |stale| warmer.renew(stale),
            );
            let mut sessions = warmer.watch_ready();
            let back = async {
                loop {
                    sessions.borrow_and_update();
                    if warmer.epoch().is_some() {
                        self.0.status.send_replace(None);
                    }
                    next_session(&mut sessions).await;
                }
            };
            tokio::select! {
                () = turn => {},
                () = back => {},
            }
            let mut due: Vec<_> = self
                .turns()
                .into_iter()
                .filter_map(|(log, turn)| (turn == Turn::Now).then_some(log))
                .collect();
            due.dedup();
            due
        }

        fn turns(&self) -> Vec<(Key, Turn)> {
            let session = self.0.warmer.epoch();
            let waits = self.0.waits.borrow();
            let unread = self.0.unread.borrow();
            unread
                .iter()
                .flat_map(|(log, holders)| holders.iter().map(move |holder| (*log, holder)))
                .map(|(log, holder)| (log, waits.turn_over_i2p(holder, session)))
                .collect()
        }

        fn try_later(&self, log: Key, holder: Key) {
            let mut unread = self.0.unread.borrow_mut();
            unread.entry(log).or_default().insert(holder);
        }

        fn ready(&self) -> Option<(u64, Adapter)> {
            let Some((epoch, session)) = self.0.warmer.current() else {
                *self.0.cached.borrow_mut() = None;
                self.0.status.send_replace(Some("waiting for I2P".into()));
                return None;
            };
            self.0.status.send_replace(None);
            let mut cached = self.0.cached.borrow_mut();
            if let Some((seen, adapter)) = cached.as_ref()
                && *seen == epoch
            {
                return Some((epoch, adapter.clone()));
            }
            let transport =
                I2pTransport::new(session, &UnassociatedKeypair::generate(), Vec::new())
                    .with_connect_timeout(self.0.connect);
            let mut noise_seed = UnassociatedKeypair::generate().to_seed();
            let noise_key = Ed25519Keypair::from_seed(noise_seed);
            noise_seed.zeroize();
            let adapter = Rc::new(i2p_adapter(transport, noise_key));
            *cached = Some((epoch, adapter.clone()));
            Some((epoch, adapter))
        }
    }

    fn named(hints: &[Hint]) -> Vec<(Key, Hint)> {
        let holder = |hint: &Hint| match hint {
            Hint::I2p(ticket) => {
                let (peer, _) = parse_ticket::<I2pSession>(ticket).ok()?;
                Some((peer.to_bytes(), hint.clone()))
            },
            _ => None,
        };
        hints.iter().filter_map(holder).collect()
    }

    impl Carrier for I2pRefresh {
        fn name(&self) -> &'static str {
            "i2p"
        }

        fn routes<'a>(&'a self, ask: &'a Ask<'a>) -> Local<'a, Vec<Route>> {
            Box::pin(async move {
                let named = named(ask.hints);
                if named.is_empty() {
                    return Vec::new();
                }
                let ready = self.ready();
                let session = ready.as_ref().map(|(epoch, _)| *epoch);
                let mut usable = Vec::new();
                for (holder, hint) in named {
                    let waits = self.0.waits.borrow();
                    match waits.turn_over_i2p(&holder, session) {
                        Turn::Now => usable.push((waits.is_waiting(&holder), hint)),
                        Turn::At(_) | Turn::Session { .. } => self.try_later(ask.key, holder),
                    }
                }
                let Some((_, adapter)) = ready else {
                    tracing::info!("waiting for I2P before refreshing an I2P-hinted log");
                    return Vec::new();
                };
                usable.sort_by_key(|(failed_before, _)| *failed_before);
                let hints: Vec<_> = usable.into_iter().map(|(_, hint)| hint).collect();
                let key = ask.key;
                adapter.routes(&Ask { key, hints: &hints }).await
            })
        }

        fn pull<'a>(
            &'a self,
            route: &'a Route,
            ask: &'a Ask<'a>,
            session: Pull,
        ) -> Local<'a, Result<StreamSyncOutcome, PullError>> {
            Box::pin(async move {
                let holder = route.peer.ok_or(PullError::Unusable)?.to_bytes();
                let Some((epoch, adapter)) = self.ready() else {
                    self.try_later(ask.key, holder);
                    return Err(PullError::Unusable);
                };
                // The session may be newer than the route, and must know the ticket too.
                let _ = adapter.routes(ask).await;
                let is_log = matches!(session, Pull::Log(_));
                let outcome = adapter.pull(route, ask, session).await;
                let mut waits = self.0.waits.borrow_mut();
                match &outcome {
                    Ok(_) => {
                        waits.answered(&holder);
                        if is_log {
                            self.0.logs.came_over_i2p(ask.key);
                        }
                    },
                    Err(error) if not_held(error) => waits.answered(&holder),
                    Err(_) => {
                        waits.failed(holder, Some(epoch));
                        self.try_later(ask.key, holder);
                    },
                }
                outcome
            })
        }
    }
}

#[cfg(not(feature = "i2p"))]
mod enabled {
    use std::convert::Infallible;
    use std::time::Duration;

    use murm_resolve::{Ask, Carrier, Local, Pull, PullError, Route};
    use murm_sync::StreamSyncOutcome;
    use tokio::sync::watch;

    use super::super::i2p::I2pRouter;
    use super::super::iroh_logs::IrohLogs;

    #[derive(Clone)]
    pub(in crate::resident_holder) struct I2pRefresh(Infallible);

    impl I2pRefresh {
        pub fn new(
            router: &I2pRouter,
            _stopped: watch::Receiver<bool>,
            _every: Duration,
            _logs: IrohLogs,
        ) -> (Self, watch::Receiver<Option<String>>) {
            let _ = router.settings();
            unreachable!("I2pRouter is uninhabited without the i2p feature")
        }

        pub fn settle(&self, _log: &[u8; 32]) {
            match self.0 {}
        }

        pub async fn retry(&self) -> Vec<[u8; 32]> {
            match self.0 {}
        }
    }

    impl Carrier for I2pRefresh {
        fn name(&self) -> &'static str {
            match self.0 {}
        }

        fn routes<'a>(&'a self, _ask: &'a Ask<'a>) -> Local<'a, Vec<Route>> {
            match self.0 {}
        }

        fn pull<'a>(
            &'a self,
            _route: &'a Route,
            _ask: &'a Ask<'a>,
            _session: Pull,
        ) -> Local<'a, Result<StreamSyncOutcome, PullError>> {
            match self.0 {}
        }
    }
}

pub(super) use enabled::I2pRefresh;
