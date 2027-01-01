use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use murm_holder::{
    Dial, HolderTarget, IrohDialer, Reach, Replication, Round, push, push_content, request_acks,
};
use murm_sync::overlay::HostPolicy;
use personae::UnassociatedKeypair;
use stickleback::edition::EditionChain;
use tokio::sync::watch;
use transport::content::HeldContent;
use transport::{IrohTransport, PeerAddr, PeerID, decode_peer_ticket};

use super::{FIRST_RETRY, LAST_RETRY, MAX_HOLDERS, ReleaseLaneSettings};
use crate::resident_holder::{HolderWaits, I2pRouter, I2pSettings, MISSING_I2P_FEATURE, Turn};

pub(super) const I2P_TICKET_PREFIX: &str = "mi2p1.";

#[derive(Clone, Debug)]
pub(super) enum HolderRoute {
    Iroh { ticket: String },
    I2p { ticket: String },
}

#[derive(Clone, Debug)]
pub(super) struct PlannedHolder {
    pub target: HolderTarget,
    pub route: HolderRoute,
}

impl PlannedHolder {
    pub fn hint(&self) -> String {
        match &self.route {
            HolderRoute::Iroh { .. } => {
                format!(
                    "peer:{}",
                    crate::settings::hex32(&self.target.holder.to_bytes())
                )
            },
            HolderRoute::I2p { ticket } => format!("i2p:{ticket}"),
        }
    }
}

pub(super) fn parse_holders(settings: &ReleaseLaneSettings) -> Result<Vec<PlannedHolder>, String> {
    if settings.holders.len() > MAX_HOLDERS {
        return Err(format!("a release goes to at most {MAX_HOLDERS} holders"));
    }
    let mut planned: Vec<PlannedHolder> = Vec::new();
    for (index, ticket) in settings.holders.iter().enumerate() {
        let (holder, route) = if ticket.starts_with(I2P_TICKET_PREFIX) {
            let holder = parse_i2p_ticket(index, ticket)?;
            (
                holder,
                HolderRoute::I2p {
                    ticket: ticket.clone(),
                },
            )
        } else {
            let (holder, addrs) = decode_peer_ticket(ticket)
                .map_err(|_| format!("holders[{index}] is not a valid holder ticket: {ticket}"))?;
            if settings.relay_only && !addrs.iter().any(|a| matches!(a, PeerAddr::Relay(_))) {
                return Err(format!(
                    "holders[{index}] names no relay, and this lane is relay-only: {ticket}"
                ));
            }
            (
                holder,
                HolderRoute::Iroh {
                    ticket: ticket.clone(),
                },
            )
        };
        if planned.iter().all(|known| known.target.holder != holder) {
            planned.push(PlannedHolder {
                target: HolderTarget {
                    holder,
                    reach: Reach::Peer(holder),
                },
                route,
            });
        }
    }
    Ok(planned)
}

#[cfg(feature = "i2p")]
fn parse_i2p_ticket(index: usize, ticket: &str) -> Result<PeerID, String> {
    transport::hidden_transport::parse_ticket::<transport::i2p::I2pSession>(ticket)
        .map(|(peer, _)| peer)
        .map_err(|_| format!("holders[{index}] is not a valid I2P ticket: {ticket}"))
}

#[cfg(not(feature = "i2p"))]
fn parse_i2p_ticket(_index: usize, _ticket: &str) -> Result<PeerID, String> {
    Err(MISSING_I2P_FEATURE.into())
}

pub(super) struct PublisherCarriers {
    iroh: Option<Arc<IrohTransport>>,
    iroh_binds: usize,
    i2p: Option<i2p_dial::I2pDialerPool>,
    owned_router: Option<I2pRouter>,
    retries: (Duration, Duration),
}

/// The rounds with one holder, and the I2P client session they used.
type Sent = (Vec<Round>, Option<u64>);

impl PublisherCarriers {
    pub async fn bind(
        root: &Path,
        holders: &[PlannedHolder],
        relay_only: bool,
        policy: HostPolicy,
        shared_router: Option<I2pRouter>,
        stopped: &watch::Receiver<bool>,
    ) -> Result<Self, String> {
        let iroh_tickets: Vec<&str> = holders
            .iter()
            .filter_map(|h| match &h.route {
                HolderRoute::Iroh { ticket } => Some(ticket.as_str()),
                HolderRoute::I2p { .. } => None,
            })
            .collect();
        let i2p_tickets: Vec<String> = holders
            .iter()
            .filter_map(|h| match &h.route {
                HolderRoute::I2p { ticket } => Some(ticket.clone()),
                HolderRoute::Iroh { .. } => None,
            })
            .collect();

        let iroh_binds = AtomicUsize::new(0);
        let iroh = match iroh_tickets.is_empty() {
            true => None,
            false => Some(bind_iroh(&iroh_tickets, relay_only, policy, &iroh_binds).await?),
        };

        let mut retries = (FIRST_RETRY, LAST_RETRY);
        let (i2p, owned_router) = match i2p_tickets.is_empty() {
            true => (None, None),
            false => {
                let (router, owned) = match shared_router {
                    Some(router) => (router, None),
                    None => {
                        let opened =
                            I2pRouter::open(root.join("i2p-router"), &I2pSettings::default())?;
                        (opened.clone(), Some(opened))
                    },
                };
                let times = router.times();
                retries = (times.first_retry, times.last_retry);
                (
                    Some(i2p_dial::I2pDialerPool::new(
                        &router,
                        i2p_tickets,
                        stopped.clone(),
                    )),
                    owned,
                )
            },
        };

        Ok(Self {
            iroh,
            iroh_binds: iroh_binds.load(Ordering::SeqCst),
            i2p,
            owned_router,
            retries,
        })
    }

    pub fn iroh_binds(&self) -> usize {
        self.iroh_binds
    }

    pub fn waits(&self) -> HolderWaits {
        HolderWaits::new(self.retries.0, self.retries.1)
    }

    pub fn turn(&self, planned: &PlannedHolder, waits: &HolderWaits) -> Turn {
        let holder = planned.target.holder.to_bytes();
        match (&planned.route, &self.i2p) {
            (HolderRoute::I2p { .. }, Some(pool)) => waits.turn_over_i2p(&holder, pool.session()),
            _ => waits.turn(&holder),
        }
    }

    pub fn i2p_ready(&self) -> bool {
        self.i2p
            .as_ref()
            .is_some_and(|pool| pool.session().is_some())
    }

    pub fn sessions(&self) -> Option<watch::Receiver<u64>> {
        self.i2p.as_ref().map(i2p_dial::I2pDialerPool::sessions)
    }

    pub fn renew(&self, stale: u64) {
        if let Some(pool) = &self.i2p {
            pool.renew(stale);
        }
    }

    pub async fn send_one(
        &mut self,
        planned: &PlannedHolder,
        log: [u8; 32],
        chain: &EditionChain,
        snapshot: &Arc<HeldContent>,
        replication: &mut Replication,
    ) -> Result<Sent, String> {
        let one = std::slice::from_ref(&planned.target);
        match &planned.route {
            HolderRoute::Iroh { .. } => {
                let carrier = self
                    .iroh
                    .as_ref()
                    .ok_or_else(|| "no iroh carrier is open for this holder".to_string())?;
                let dialer = IrohDialer::new(carrier.clone());
                let rounds = run_rounds(&dialer, one, log, chain, snapshot, replication);
                Ok((rounds.await, None))
            },
            HolderRoute::I2p { .. } => {
                let pool = self
                    .i2p
                    .as_mut()
                    .ok_or_else(|| MISSING_I2P_FEATURE.to_string())?;
                let (rounds, session) = pool.send(one, log, chain, snapshot, replication).await?;
                Ok((rounds, Some(session)))
            },
        }
    }

    pub async fn shutdown(mut self) {
        self.i2p = None;
        if let Some(router) = self.owned_router.take() {
            let _ = router.shutdown().await;
        }
    }
}

async fn run_rounds(
    dialer: &dyn Dial,
    one: &[HolderTarget],
    log: [u8; 32],
    chain: &EditionChain,
    snapshot: &Arc<HeldContent>,
    replication: &mut Replication,
) -> Vec<Round> {
    let mut rounds = push(chain, log, one, &[dialer]).await;
    if rounds.iter().all(|round| round.result.is_ok()) {
        rounds = push_content(snapshot, log, one, &[dialer]).await;
    }
    if rounds.iter().all(|round| round.result.is_ok()) {
        rounds = request_acks(replication, one, &[dialer]).await;
    }
    rounds
}

async fn bind_iroh(
    tickets: &[&str],
    relay_only: bool,
    mut policy: HostPolicy,
    iroh_binds: &AtomicUsize,
) -> Result<Arc<IrohTransport>, String> {
    let mut builder = IrohTransport::builder_for(&UnassociatedKeypair::generate());
    policy.mdns = None;
    if relay_only {
        builder = builder.relay_only();
    }
    iroh_binds.fetch_add(1, Ordering::SeqCst);
    let carrier = policy
        .configure_carrier(builder)
        .bind()
        .await
        .map_err(|error| error.to_string())?;
    for (index, ticket) in tickets.iter().enumerate() {
        carrier
            .add_peer_ticket(ticket)
            .await
            .map_err(|_| format!("holders[{index}] is not a valid holder ticket: {ticket}"))?;
    }
    Ok(Arc::new(carrier))
}

#[cfg(feature = "i2p")]
mod i2p_dial {
    use std::sync::Arc;
    use std::time::Duration;

    use murm_holder::{HolderTarget, Replication, Round, TransportDialer};
    use personae::{Ed25519Keypair, UnassociatedKeypair};
    use stickleback::edition::EditionChain;
    use tokio::sync::watch;
    use transport::content::HeldContent;
    use transport::i2p_transport::I2pTransport;
    use zeroize::Zeroize;

    use super::run_rounds;
    use crate::resident_holder::{I2pRouter, TransientWarmer};

    pub(super) struct I2pDialerPool {
        warmer: TransientWarmer,
        connect: Duration,
        tickets: Vec<String>,
        carrier_key: UnassociatedKeypair,
        noise_seed: [u8; 32],
        current: Option<(u64, TransportDialer<I2pTransport>)>,
    }

    impl Drop for I2pDialerPool {
        fn drop(&mut self) {
            self.noise_seed.zeroize();
        }
    }

    impl I2pDialerPool {
        pub fn new(
            router: &I2pRouter,
            tickets: Vec<String>,
            stopped: watch::Receiver<bool>,
        ) -> Self {
            Self {
                warmer: router.spawn_transient_warmer(stopped),
                connect: router.times().connect,
                tickets,
                carrier_key: UnassociatedKeypair::generate(),
                noise_seed: UnassociatedKeypair::generate().to_seed(),
                current: None,
            }
        }

        pub fn session(&self) -> Option<u64> {
            self.warmer.epoch()
        }

        pub fn sessions(&self) -> watch::Receiver<u64> {
            self.warmer.watch_ready()
        }

        pub fn renew(&self, stale: u64) {
            self.warmer.renew(stale);
        }

        pub async fn send(
            &mut self,
            one: &[HolderTarget],
            log: [u8; 32],
            chain: &EditionChain,
            snapshot: &Arc<HeldContent>,
            replication: &mut Replication,
        ) -> Result<(Vec<Round>, u64), String> {
            let Some((epoch, session)) = self.warmer.current() else {
                self.current = None;
                return Err("waiting for I2P".into());
            };
            if self.current.as_ref().is_none_or(|(seen, _)| *seen != epoch) {
                let transport = I2pTransport::new(session, &self.carrier_key, Vec::new())
                    .with_connect_timeout(self.connect);
                for ticket in &self.tickets {
                    transport
                        .add_peer_ticket(ticket)
                        .map_err(|_| "an I2P holder ticket could not be loaded".to_string())?;
                }
                let noise = Ed25519Keypair::from_seed(self.noise_seed);
                self.current = Some((epoch, TransportDialer::new("i2p", transport, noise)));
            }
            let (_, dialer) = self.current.as_ref().expect("dialer was just initialized");
            let rounds = run_rounds(dialer, one, log, chain, snapshot, replication).await;
            Ok((rounds, epoch))
        }
    }
}

#[cfg(not(feature = "i2p"))]
mod i2p_dial {
    use std::convert::Infallible;
    use std::sync::Arc;

    use murm_holder::{HolderTarget, Replication, Round};
    use stickleback::edition::EditionChain;
    use tokio::sync::watch;
    use transport::content::HeldContent;

    use crate::resident_holder::I2pRouter;

    pub(super) struct I2pDialerPool(Infallible);

    impl I2pDialerPool {
        pub fn new(
            router: &I2pRouter,
            _tickets: Vec<String>,
            _stopped: watch::Receiver<bool>,
        ) -> Self {
            let _ = router.settings();
            unreachable!("I2pRouter is uninhabited without the i2p feature")
        }

        pub fn session(&self) -> Option<u64> {
            match self.0 {}
        }

        pub fn sessions(&self) -> watch::Receiver<u64> {
            match self.0 {}
        }

        pub fn renew(&self, _stale: u64) {
            match self.0 {}
        }

        pub async fn send(
            &mut self,
            _one: &[HolderTarget],
            _log: [u8; 32],
            _chain: &EditionChain,
            _snapshot: &Arc<HeldContent>,
            _replication: &mut Replication,
        ) -> Result<(Vec<Round>, u64), String> {
            match self.0 {}
        }
    }
}
