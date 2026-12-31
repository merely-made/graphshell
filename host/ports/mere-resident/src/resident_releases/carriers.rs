use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use murm_holder::{
    Dial, HolderTarget, IrohDialer, Reach, Replication, Round, push, push_content, request_acks,
};
use murm_sync::overlay::HostPolicy;
use personae::UnassociatedKeypair;
use stickleback::edition::EditionChain;
use tokio::sync::watch;
use transport::content::HeldContent;
use transport::{IrohTransport, PeerAddr, PeerID, decode_peer_ticket};

use super::{MAX_HOLDERS, ReleaseLaneSettings};
use crate::resident_holder::{I2pRouter, I2pSettings, MISSING_I2P_FEATURE};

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
                format!("peer:{}", crate::settings::hex32(&self.target.holder.to_bytes()))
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
            let (holder, addrs) = decode_peer_ticket(ticket).map_err(|_| {
                format!("holders[{index}] is not a valid holder ticket: {ticket}")
            })?;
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
}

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
                (
                    Some(i2p_dial::I2pDialerPool::new(
                        router,
                        i2p_tickets,
                        stopped.clone(),
                    )?),
                    owned,
                )
            },
        };

        Ok(Self {
            iroh,
            iroh_binds: iroh_binds.load(Ordering::SeqCst),
            i2p,
            owned_router,
        })
    }

    pub fn iroh_binds(&self) -> usize {
        self.iroh_binds
    }

    pub async fn wait_i2p_ready(&mut self) {
        match &mut self.i2p {
            Some(pool) => pool.wait_ready().await,
            None => std::future::pending().await,
        }
    }

    pub async fn send_one(
        &mut self,
        planned: &PlannedHolder,
        log: [u8; 32],
        chain: &EditionChain,
        snapshot: &Arc<HeldContent>,
        replication: &mut Replication,
    ) -> Result<Vec<Round>, String> {
        let one = std::slice::from_ref(&planned.target);
        match &planned.route {
            HolderRoute::Iroh { .. } => {
                let carrier = self
                    .iroh
                    .as_ref()
                    .ok_or_else(|| "no iroh carrier is open for this holder".to_string())?;
                let dialer = IrohDialer::new(carrier.clone());
                Ok(run_rounds(&dialer, one, log, chain, snapshot, replication).await)
            },
            HolderRoute::I2p { .. } => {
                let pool = self
                    .i2p
                    .as_mut()
                    .ok_or_else(|| MISSING_I2P_FEATURE.to_string())?;
                pool.send(one, log, chain, snapshot, replication).await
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
    use transport::i2p::I2pSession;
    use transport::i2p_transport::I2pTransport;
    use zeroize::Zeroize;

    use super::run_rounds;
    use crate::resident_holder::{I2pRouter, TransientWarmer};

    const DIAL_CONNECT_TIMEOUT: Duration = Duration::from_secs(90);

    pub(super) struct I2pDialerPool {
        warmer: TransientWarmer,
        ready_rx: watch::Receiver<u64>,
        tickets: Vec<String>,
        carrier_key: UnassociatedKeypair,
        noise_seed: [u8; 32],
        current: Option<(u64, I2pSession, TransportDialer<I2pTransport>)>,
    }

    impl Drop for I2pDialerPool {
        fn drop(&mut self) {
            self.noise_seed.zeroize();
        }
    }

    impl I2pDialerPool {
        pub fn new(
            router: I2pRouter,
            tickets: Vec<String>,
            stopped: watch::Receiver<bool>,
        ) -> Result<Self, String> {
            let warmer = router.spawn_transient_warmer(stopped);
            let ready_rx = warmer.watch_ready();
            let carrier_key = UnassociatedKeypair::generate();
            let noise_seed = UnassociatedKeypair::generate().to_seed();
            Ok(Self {
                warmer,
                ready_rx,
                tickets,
                carrier_key,
                noise_seed,
                current: None,
            })
        }

        pub async fn wait_ready(&mut self) {
            let _ = self.ready_rx.changed().await;
        }

        pub async fn send(
            &mut self,
            one: &[HolderTarget],
            log: [u8; 32],
            chain: &EditionChain,
            snapshot: &Arc<HeldContent>,
            replication: &mut Replication,
        ) -> Result<Vec<Round>, String> {
            let Some(session) = self.warmer.current() else {
                self.current = None;
                return Err("waiting for I2P".into());
            };
            let epoch = *self.ready_rx.borrow_and_update();
            if self
                .current
                .as_ref()
                .is_none_or(|(seen_epoch, s, _)| *seen_epoch != epoch || !s.is_alive())
            {
                let transport =
                    I2pTransport::new(session.clone(), &self.carrier_key, Vec::new())
                        .with_connect_timeout(DIAL_CONNECT_TIMEOUT);
                for ticket in &self.tickets {
                    transport
                        .add_peer_ticket(ticket)
                        .map_err(|_| "an I2P holder ticket could not be loaded".to_string())?;
                }
                let dialer = TransportDialer::new(
                    "i2p",
                    transport,
                    Ed25519Keypair::from_seed(self.noise_seed),
                );
                self.current = Some((epoch, session, dialer));
            }
            let (_, _, dialer) = self.current.as_ref().expect("dialer was just initialized");
            let rounds = run_rounds(dialer, one, log, chain, snapshot, replication).await;
            if rounds.iter().any(|round| round.result.is_err()) {
                // Fresh transient SAM session per redial avoids stale negative LeaseSet state.
                self.current = None;
                self.warmer.drop_session();
            }
            Ok(rounds)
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

    use crate::resident_holder::{I2pRouter, MISSING_I2P_FEATURE};

    pub(super) struct I2pDialerPool(Infallible);

    impl I2pDialerPool {
        pub fn new(
            _router: I2pRouter,
            _tickets: Vec<String>,
            _stopped: watch::Receiver<bool>,
        ) -> Result<Self, String> {
            Err(MISSING_I2P_FEATURE.into())
        }

        pub async fn wait_ready(&mut self) {
            match self.0 {}
        }

        pub async fn send(
            &mut self,
            _one: &[HolderTarget],
            _log: [u8; 32],
            _chain: &EditionChain,
            _snapshot: &Arc<HeldContent>,
            _replication: &mut Replication,
        ) -> Result<Vec<Round>, String> {
            match self.0 {}
        }
    }
}
