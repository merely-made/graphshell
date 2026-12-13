// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Resident owner of Graphshell's durable personal-graph replica.

use std::collections::BTreeMap;
use std::path::PathBuf;

use chirograph::{
    ActionFormChoiceV1, ActionFormFieldV1, ActionFormV1, CardValueV1, PortableCardV1,
};
use muniment::RedbBackend;
use murm_sync::overlay::{HostPolicy, MdnsDiscoveryMode};
use murm_sync::{
    DocumentGate, IrohOverlay, JoinedSpace, KnownPeer, OverlayHost, SyncHooksList, SyncStatus,
    sync_overlay_topic,
};
use personae::{CarrierKeypair, DeviceKeypair, IdentityProvider};
use std::sync::Arc;
use stickleback::JoinError;

use stickleback::DataKeyring;
use tokio::sync::{Mutex, RwLock};
use transport::{
    BindIps, BlobHash, BlobLease, BlobReadAuthorizer, BlobScope, BlobStore, IrohTransport, PeerID,
    RelayUrl,
};
use uuid::Uuid;

use crate::door::browser_host::now_ms;
use crate::sync::graph_keys::{GraphKeyError, GraphKeyGroup};
use crate::sync::graph_seats::{Seats, sealing_roots};
use crate::sync::listed_device::{ListedDevice, ListedError};
use incipit_session::transfer_offer::{TransferOfferV1, offers_in, transfer_offer_rule};

use crate::door::identity_endpoint::{
    SupplementalCard, TRANSFER_ACCEPT_INTENT, TRANSFER_ACCEPT_SCHEMA,
};
use crate::door::identity_projection::IdentityProjectionAction;
use incipit_session::personal_sync::{
    IncipitFold, PersonalGraphError, PersonalGraphEvent, PersonalGraphExt,
    PersonalGraphIdentityError, PersonalGraphReplica, SyncRoster, SyncSelection, accept_into,
};

pub mod domain_media;

const MAX_NODE_CARDS: usize = 128;
// Lease names are durable ownership labels. Keep the historical spelling so
// existing personal-graph bytes remain discoverable after the Djinn rename.
const PERSONAL_STAGE_LEASE: &str = "graphshell.transfer";
const PERSONAL_FETCH_LEASE: &str = "graphshell.fetch";

fn parse_node_id(value: &str) -> Result<[u8; 32], ()> {
    let value = value.trim();
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(());
    }
    let mut node = [0_u8; 32];
    for (slot, pair) in node.iter_mut().zip(value.as_bytes().chunks_exact(2)) {
        let pair = std::str::from_utf8(pair).map_err(|_| ())?;
        *slot = u8::from_str_radix(pair, 16).map_err(|_| ())?;
    }
    Ok(node)
}

#[derive(Clone, Debug)]
pub struct PersonalSyncHostConfig {
    pub graph: [u8; 32],
    pub store_path: PathBuf,
    pub roster: SyncRoster,
    pub selection: SyncSelection,
    pub peer_tickets: Vec<String>,
    /// Stored dial hints: each paired device's last known endpoint ticket, as
    /// persisted by the cached-address rung. Unlike `peer_tickets`, applied
    /// best-effort: an argument the owner just typed should fail loudly, but a
    /// hint recorded last week must degrade to "discovery will have to find
    /// them" rather than stop the host from opening.
    pub peer_hints: Vec<String>,
    /// Per-graph transport node ids of paired devices.
    ///
    /// This is what pairing persists. A ticket carries the peer's current
    /// address and is rebuilt on every bind, so a stored ticket goes stale the
    /// next time that device restarts. A node id is derived from the peer's
    /// master seed and this graph's salt, so it is stable; mDNS supplies the
    /// address that the ticket used to carry.
    pub paired_nodes: Vec<[u8; 32]>,
    /// iroh relays to register. Empty leaves this transport LAN-only.
    pub relay_urls: Vec<RelayUrl>,
    /// Where the endpoint binds: [`BindIps::WILDCARD`] for a real run,
    /// [`BindIps::LOOPBACK`] for a single-host test (long-runs D1).
    pub bind: BindIps,
    /// Local discovery; a real run uses `Some(Active)`, which makes a paired
    /// node dialable without a ticket, and a single-host test `None`.
    pub mdns: Option<MdnsDiscoveryMode>,
}

#[derive(Debug, thiserror::Error)]
pub enum PersonalSyncHostError {
    #[error(transparent)]
    Store(#[from] muniment::StoreError),
    #[error(transparent)]
    Identity(#[from] PersonalGraphIdentityError),
    #[error(transparent)]
    IdentityProvider(#[from] personae::IdentityError),
    #[error(transparent)]
    Graph(#[from] PersonalGraphError),
    #[error(transparent)]
    Join(#[from] JoinError),
    #[error("personal-sync transport failed: {0}")]
    Transport(String),
    #[error("personal-sync store path has no parent")]
    MissingStoreParent,
    #[error(transparent)]
    Listed(#[from] ListedError),
}

/// The key this device's transport binds for one graph.
enum TransportKey {
    /// An older build's, made only by tests (persona document D58).
    #[cfg(test)]
    Attested(personae::DerivedKeypair),
    Listed(DeviceKeypair),
}

impl TransportKey {
    fn public(&self) -> [u8; 32] {
        match self {
            #[cfg(test)]
            Self::Attested(key) => key.keypair().public_key().to_bytes(),
            Self::Listed(key) => key.keypair().public_key().to_bytes(),
        }
    }
}

/// The seat this device opens a graph with: listed under its persona, or,
/// in tests only, an older build's attested seat (persona document D58).
#[derive(Clone, Copy)]
enum Seat<'a> {
    Listed(&'a ListedDevice),
    #[cfg(test)]
    Attested(&'a Arc<dyn IdentityProvider>),
}

/// Durable replica, live space sync sessions, and transport kept by the device host.
pub struct PersonalSyncHost {
    graph: [u8; 32],
    store_path: PathBuf,
    // Intake, authoring and projection share this replica's roster. Holding
    // the mutex through admission also makes a roster change wait for writes
    // already being admitted, rather than publishing half of a policy change.
    replica: Arc<Mutex<PersonalGraphReplica<RedbBackend>>>,
    joined: JoinedSpace<PersonalGraphExt>,
    network: OverlayHost,
    /// Bytes this device serves to its paired siblings, and the bytes it has
    /// fetched from them.
    ///
    /// Disk-backed rather than in memory: this store IS the durable copy for
    /// a transfer in flight, so a host restart between "fetched" and "applied"
    /// must not send the bytes back over the wire. It is also why a device can
    /// still answer for a blob after the session that received it ended.
    blobs: Arc<BlobStore>,
    /// Compatibility `open` owns its dedicated store; process custody is borrowed.
    owns_blob_store: bool,
    blob_authority: BlobReadAuthorizer,
    blob_scope: BlobScope,
    /// This device's Personae root, which is how the graph names it as a
    /// reader. Distinct from the per-graph node id, which names reachability.
    own_root: [u8; 32],
    /// This device's seat in the graph's key group.
    key_group: Mutex<GraphKeyGroup>,
    /// The keyring intake reads. Shared rather than captured, for the same
    /// reason the roster is: a device keyed while the host runs must start
    /// reading sealed operations without a restart.
    keys: Arc<RwLock<Option<Arc<DataKeyring>>>>,
    seals: super::personal_seals::PersonalGraphSeals,
    sibling_topics: Mutex<Vec<[u8; 32]>>,
    /// The door every lane on this graph's space joins behind (D64).
    door: super::personal_door::PersonalGraphDoor,
    /// This device's writer when it writes the graph listed (D84).
    listed_writer: Option<stickleback::Writer>,
    /// An upgrading device's old attested seat, kept only until its listed
    /// seat holds the key, to seat it (D85).
    retiring: Mutex<Option<GraphKeyGroup>>,
    /// Deterministic failure injection for key-transition rollback tests.
    #[cfg(test)]
    fail_next_key_author: std::sync::atomic::AtomicBool,
}

impl PersonalSyncHost {
    /// Open the graph as `device`, listed under its persona (D84). No graph
    /// opens attested since P5 (persona document D58).
    pub async fn open_listed<P: IdentityProvider + ?Sized>(
        identity: &P,
        device: &ListedDevice,
        config: PersonalSyncHostConfig,
    ) -> Result<Self, PersonalSyncHostError> {
        Self::open_owning(identity, Seat::Listed(device), config, None).await
    }

    /// The physical review fixture reaches only the designated private
    /// interface and must never request a router mapping or advertise itself.
    #[cfg(test)]
    pub(crate) async fn open_listed_lan_for_test<P: IdentityProvider + ?Sized>(
        identity: &P,
        device: &ListedDevice,
        config: PersonalSyncHostConfig,
    ) -> Result<Self, PersonalSyncHostError> {
        let ip = config.bind.v4;
        assert!(ip.is_private() && config.relay_urls.is_empty() && config.mdns.is_none());
        Self::open_owning(identity, Seat::Listed(device), config, Some(ip.into())).await
    }

    /// An older build's attested device, for the tests of an upgrade (D85)
    /// and of the door refusing one (D58).
    #[cfg(test)]
    pub(crate) async fn open_attested(
        identity: &Arc<dyn IdentityProvider>,
        config: PersonalSyncHostConfig,
    ) -> Result<Self, PersonalSyncHostError> {
        Self::open_owning(identity.as_ref(), Seat::Attested(identity), config, None).await
    }

    async fn open_owning<P: IdentityProvider + ?Sized>(
        identity: &P,
        seat: Seat<'_>,
        config: PersonalSyncHostConfig,
        lan_only: Option<std::net::IpAddr>,
    ) -> Result<Self, PersonalSyncHostError> {
        let blob_root = config.store_path.with_extension("blobs");
        let blobs = Arc::new(
            BlobStore::open(&blob_root)
                .await
                .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?,
        );
        // Keep the private owner until construction succeeds or cleanup completes.
        let opened = async {
            let authority = BlobReadAuthorizer::new();
            let scope = BlobScope::new(config.graph);
            // Isolated callers reopen the former dedicated store. Resident hosts
            // import these tags into scoped leases before borrowing shared custody.
            for hash in blobs
                .retained_hashes()
                .await
                .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?
            {
                authority.retain(scope, hash);
            }
            Self::open_as(identity, seat, config, blobs.clone(), authority, lan_only).await
        }
        .await;
        match opened {
            Ok(mut host) => {
                host.owns_blob_store = true;
                Ok(host)
            },
            Err(error) => {
                if let Err(cleanup) = blobs.shutdown().await {
                    return Err(PersonalSyncHostError::Transport(format!(
                        "{error}; private blob store cleanup failed: {cleanup}"
                    )));
                }
                Err(error)
            },
        }
    }

    /// [`Self::open_listed`] against the process owner's shared physical
    /// store.
    pub async fn open_listed_with_blob_custody<P: IdentityProvider + ?Sized>(
        identity: &P,
        device: &ListedDevice,
        config: PersonalSyncHostConfig,
        blobs: Arc<BlobStore>,
        blob_authority: BlobReadAuthorizer,
    ) -> Result<Self, PersonalSyncHostError> {
        Self::open_as(identity, Seat::Listed(device), config, blobs, blob_authority, None).await
    }

    /// Listed, the transport binds the graph's carrier key, the replica
    /// writes as the graph's listed writer, the key group holds a listed
    /// seat, and the door offers the persona's documents (D72, D73, D78).
    /// `identity` opens only an upgrading device's old seat (D85).
    async fn open_as<P: IdentityProvider + ?Sized>(
        identity: &P,
        seat: Seat<'_>,
        config: PersonalSyncHostConfig,
        blobs: Arc<BlobStore>,
        blob_authority: BlobReadAuthorizer,
        lan_only: Option<std::net::IpAddr>,
    ) -> Result<Self, PersonalSyncHostError> {
        let parent = config
            .store_path
            .parent()
            .ok_or(PersonalSyncHostError::MissingStoreParent)?;
        std::fs::create_dir_all(parent).map_err(|error| {
            PersonalSyncHostError::Store(muniment::StoreError::Backend(error.to_string()))
        })?;
        let backend = RedbBackend::open(&config.store_path)?;
        let transport_key = match seat {
            Seat::Listed(device) => TransportKey::Listed(device.carrier()?),
            #[cfg(test)]
            Seat::Attested(identity) => TransportKey::Attested(identity.derived_keypair(
                &incipit_session::personal_sync::personal_graph_identity_salt(config.graph),
            )?),
        };
        let transport_public = transport_key.public();
        // The host knows which device it is; callers should not have to say so.
        // Leaving this to the caller is what makes an addressed-object filter
        // quietly inert, which is worse than absent because the lane still
        // looks configured. The transfer rule registers unconditionally: it
        // governs how a carrier node behaves when its facet is *not* selected,
        // so gating the rule on the lane would disable exactly the case it is
        // for. One carrier class exists today; a second composes here.
        let device = hex(&transport_public);
        let selection = config
            .selection
            .with_local_device(&device)
            .with_synthetic_addresses([transfer_offer_rule()]);
        // An older build's attested seat, beside the graph store and named
        // for the same graph, sealed because it holds long-term private keys
        // and ratchet state; read now only by an upgrading device (D85).
        let key_root = config.store_path.with_extension("keys");
        let (mut replica, writer, offer, opened) = match seat {
            Seat::Listed(device) => {
                let writer = device.writer()?;
                let presented = device.documents()?;
                let mut replica = PersonalGraphReplica::for_writer(
                    backend,
                    config.graph,
                    writer.clone(),
                    config.roster.clone(),
                    selection,
                );
                // In the log before anything this writer authors, so peers
                // can tell whose it is (D73). Sync carries it.
                replica
                    .present(presented.persona.clone(), presented.device.clone())
                    .await?;
                // Apart from the attested seat's, which stays for history (D85).
                let opened = GraphKeyGroup::open_listed(
                    &writer,
                    &device.agreement()?,
                    config.graph,
                    &config.store_path.with_extension("listed-keys"),
                );
                (replica, Some(writer), murm_sync::Offered::Documents(presented), opened)
            },
            #[cfg(test)]
            Seat::Attested(identity) => (
                PersonalGraphReplica::for_identity(
                    backend,
                    config.graph,
                    Arc::clone(identity),
                    config.roster.clone(),
                    selection,
                )?,
                None,
                super::personal_door::attested_offer(identity.as_ref(), config.graph)?,
                GraphKeyGroup::open(identity.as_ref(), config.graph, &key_root),
            ),
        };
        let opened = opened.map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        let mut key_group = opened.group;
        // Catch up on whatever the lane already said about keys. This runs
        // before anything is projected, because until it does this device may
        // hold sealed operations it has the key for and does not know it.
        let caught_up =
            incipit_session::personal_sync::key_agreement(&replica.sync_store(), config.graph)
                .await
                .map_err(PersonalSyncHostError::Graph)?;
        // Who the graph's documents list, for listed seats (D78).
        let writers =
            incipit_session::personal_sync::graph_writers(&replica.sync_store(), config.graph)
                .await
                .map_err(PersonalSyncHostError::Graph)?;
        if !caught_up.is_empty() {
            match key_group.absorb_admitted(&caught_up, &config.roster, &writers) {
                Ok(report) => tracing::info!(
                    steps = caught_up.len(),
                    installed = report.installed,
                    ineligible = report.ineligible,
                    unreadable = report.unreadable,
                    "read the graph's key agreement"
                ),
                Err(error) => tracing::warn!(%error, "could not read the graph's key agreement"),
            }
        }
        // Upgrading, the old seat is opened as before, to seat the listed
        // one; once that holds the key it is never opened again (D85).
        let retiring = match seat {
            Seat::Listed(_) if !key_group.is_keyed() => {
                GraphKeyGroup::open_existing(identity, config.graph, &key_root)
                    .map_err(key_error)?
            },
            _ => None,
        };
        let keyring = key_group
            .keyring()
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        if let Some(keyring) = keyring.clone() {
            replica.set_keyring(keyring);
            tracing::info!(graph = %hex(&config.graph), "this device holds the graph's key");
        }
        let keys = Arc::new(RwLock::new(keyring));
        let blob_scope = BlobScope::new(config.graph);
        blob_authority.replace_readers(blob_scope, config.paired_nodes.iter().copied());
        for hash in blobs
            .leased_hashes(blob_scope)
            .await
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?
        {
            blob_authority.retain(blob_scope, hash);
        }
        // Active mDNS is what makes a paired node id dialable without a stored
        // ticket: it writes the peer's address into the address book. Tagging
        // the id onto the overlay gives it a record first, so it is in gossip's
        // bootstrap set and the dial waits for that address (pairing plan D1b).
        // g5_peer's H10 receipts dialled a known id in a retry loop instead, so
        // they never exercised this path.
        //
        // `.scoped_blobs` serves the iroh-blobs ALPN off this same endpoint, so
        // a sibling reaches bytes through the pairing it already has. Without
        // it the lane replicated `ObserveBlobAvailability` records saying which
        // device held which blob, and offered no way to ask for one.
        let carrier = match &transport_key {
            #[cfg(test)]
            TransportKey::Attested(key) => IrohTransport::builder_for(key),
            TransportKey::Listed(key) => IrohTransport::builder_for(key),
        }
        .scoped_blobs(&blobs, blob_scope, blob_authority.clone());
        let carrier = match lan_only {
            Some(ip) => carrier.lan_only(ip),
            None => carrier,
        };
        let overlay = sync_overlay_topic(config.graph);
        let network = OverlayHost::bind(
            carrier,
            IrohOverlay::builder().gossip(),
            overlay,
            &HostPolicy {
                mdns: config.mdns.clone(),
                relay_urls: config.relay_urls.clone(),
                bind: config.bind,
            },
        )
        .await
        .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        // The selection above was stamped with a device key derived before the
        // bind. If the transport ever named itself differently, offers would be
        // filtered against an identity no peer addresses, and the symptom would
        // be an empty inbox rather than an error.
        if network.local_peer_id().to_bytes() != transport_public {
            return Err(PersonalSyncHostError::Transport(format!(
                "transport bound as {} but this device addresses itself as {device}",
                hex(&network.local_peer_id().to_bytes())
            )));
        }
        network
            .seed_peers(config.paired_nodes.iter().copied())
            .await
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        for ticket in &config.peer_tickets {
            network
                .add_peer_ticket(ticket)
                .await
                .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        }
        // Best-effort, unlike the loop above, and the difference is the
        // provenance of the string: an argument the owner just typed should
        // fail loudly, a hint recorded weeks ago must degrade. A device whose
        // stored hint has rotted still opens, still serves, and still reaches
        // anything discovery can find; it has only lost the shortcut.
        for rejected in network.seed_peer_hints(config.peer_hints.clone()).await {
            tracing::warn!(
                error = %rejected.error,
                "a stored dial hint did not parse; skipping it"
            );
        }
        let store = replica.sync_store();
        let replica = Arc::new(Mutex::new(replica));
        let admitting = Arc::clone(&replica);
        let intake_keys = Arc::clone(&keys);
        let graph = config.graph;
        let (endpoint, gossip) = network
            .overlay()
            .space_parts()
            .ok_or_else(|| PersonalSyncHostError::Transport("gossip is unavailable".into()))?;
        // The roster's personas only, asked at the door before sync (D57).
        let door = super::personal_door::PersonalGraphDoor::open(offer, config.roster.clone());
        let joined = JoinedSpace::join_gated::<_, u64, _, _, _>(
            &endpoint,
            &gossip,
            // Scoped to kind AND graph: two personal graphs on one endpoint
            // would otherwise share a protocol id and stop converging.
            stickleback::lane_id("graphshell/personal-graph/v1", graph),
            store,
            graph,
            move |operation| {
                let admitting = Arc::clone(&admitting);
                let intake_keys = Arc::clone(&intake_keys);
                async move {
                    match accept_incoming(&admitting, &intake_keys, graph, &operation).await {
                        Ok(inserted) => inserted,
                        Err(error) => {
                            // A refused operation and a failed one both have to
                            // answer `false` to space sync, so the cause survives
                            // only if it is logged here. Without this, a peer
                            // whose intake is broken looks exactly like a peer
                            // correctly refusing an off-roster writer.
                            tracing::warn!(
                                graph = %short_hex(&graph),
                                operation = %short_hex(operation.hash.as_bytes()),
                                writer = %short_hex(operation.header.verifying_key.as_bytes()),
                                %error,
                                "personal sync could not process an incoming operation"
                            );
                            false
                        },
                    }
                }
            },
            SyncHooksList::<p2panda_core::Topic>::new(),
            door.gate(),
        )
        .await?;

        let members = key_group.members().map_err(key_error)?;
        let own_root = match seat {
            Seat::Listed(device) => device.master(),
            #[cfg(test)]
            Seat::Attested(identity) => identity.master_public_key().to_bytes(),
        };
        let seats = Seats::read(graph, &caught_up, &writers);
        let (current_roots, historical_roots) =
            sealing_roots(&seats, &members, key_group.member(), own_root);
        let current_keys = keys.read().await.clone();
        let can_write = current_keys.is_some() && members.contains(&key_group.member());
        let seals = super::personal_seals::PersonalGraphSeals(Arc::new(std::sync::RwLock::new(
            super::personal_seals::SealingState {
                keys: current_keys,
                current_roots,
                historical_roots,
                can_write,
                revision: 0,
                writers,
            },
        )));
        let host = Self {
            graph,
            store_path: config.store_path,
            replica,
            joined,
            network,
            blobs,
            owns_blob_store: false,
            blob_authority,
            blob_scope,
            own_root,
            key_group: Mutex::new(key_group),
            keys,
            seals,
            sibling_topics: Mutex::new(Vec::new()),
            door,
            listed_writer: writer,
            retiring: Mutex::new(retiring),
            #[cfg(test)]
            fail_next_key_author: std::sync::atomic::AtomicBool::new(false),
        };
        // Publish last, because it needs the joined lane. A device that never
        // publishes can never be added, so a failure here is reported rather
        // than swallowed; it is not fatal, since the next open tries again.
        if let Some(bundle) = opened.publish {
            match bundle.to_bytes() {
                Ok(bytes) => {
                    if let Err(error) = host
                        .author(vec![PersonalGraphEvent::PublishPrekey { bundle: bytes }])
                        .await
                    {
                        tracing::warn!(
                            %error,
                            "this device could not publish its group pre-key, so no member can                              key it yet; a receive-only device cannot author at all and needs its                              pre-key carried with its pairing facts instead"
                        );
                    } else {
                        tracing::info!(graph = %hex(&graph), "published this device's group pre-key");
                    }
                },
                Err(error) => tracing::warn!(%error, "group pre-key would not encode"),
            }
        }
        Ok(host)
    }

    pub fn graph(&self) -> [u8; 32] {
        self.graph
    }

    /// Borrow the existing graph carrier for the resident's attested compute
    /// discovery protocol. Discovery still checks current graph readers.
    #[cfg(feature = "inference-stages")]
    pub(crate) fn stage_transport(&self) -> &IrohTransport {
        self.network.carrier()
    }

    /// The gate a sibling lane on this graph's space joins behind (D64).
    pub fn gate(&self) -> Arc<DocumentGate> {
        self.door.gate()
    }

    pub(crate) fn private_persona_gate(
        &self,
        principal: [u8; 32],
    ) -> Result<Arc<DocumentGate>, String> {
        if principal != self.own_root {
            return Err("private lane belongs to a different persona".into());
        }
        Ok(self.door.private_persona(principal))
    }

    /// Have a sibling lane judge its sessions again when the roster changes.
    pub fn follow(&self, follower: impl Fn() -> bool + Send + Sync + 'static) {
        self.door.follow(follower);
    }

    /// The roster as it changes, for a space that takes the graph's personas.
    pub fn roster_changes(&self) -> tokio::sync::watch::Receiver<SyncRoster> {
        self.door.roster_changes()
    }

    /// The space host and gossip peers a sibling lane joins with, as owned
    /// clones. What lets carriage ride this same bound endpoint instead of
    /// opening a second one per device.
    pub fn space_parts(&self) -> Option<(murm_sync::SpaceHost, murm_sync::GossipPeers)> {
        self.network.overlay().space_parts()
    }

    /// Tag a peer with additional overlay topics, keeping its existing tags.
    ///
    /// The append form a sibling lane must use: `set_topics` replaces, so a
    /// second lane tagging through it would clobber this lane's overlay.
    pub async fn add_topics(
        &self,
        node: [u8; 32],
        topics: &[[u8; 32]],
    ) -> Result<(), PersonalSyncHostError> {
        let peer = PeerID::from_bytes(&node)
            .map_err(|error| PersonalSyncHostError::Transport(format!("peer node id: {error}")))?;
        self.network
            .overlay()
            .add_topics(peer, topics)
            .await
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))
    }

    /// Live, non-exporting access to this graph's existing encryption group.
    pub fn seals(&self) -> super::personal_seals::PersonalGraphSeals {
        self.seals.clone()
    }

    /// Keep a sibling overlay on current peers and peers paired later.
    pub async fn register_sibling_topic(
        &self,
        topic: [u8; 32],
    ) -> Result<(), PersonalSyncHostError> {
        let mut topics = self.sibling_topics.lock().await;
        if !topics.contains(&topic) {
            topics.push(topic);
        }
        for peer in self.known_peers().await? {
            self.add_topics(peer.peer.to_bytes(), &[topic]).await?;
        }
        Ok(())
    }

    /// This device's blob store: what it serves to siblings, and where a
    /// fetched blob lands.
    pub fn blobs(&self) -> &BlobStore {
        &self.blobs
    }

    /// Fetch a blob from a paired device that has advertised holding it.
    ///
    /// `node` is the peer's per-graph transport node id, the same identifier
    /// pairing persists and the overlay dials. On success the bytes are in the
    /// local store and flushed, so a restart before the caller applies them
    /// does not cost a second transfer.
    ///
    /// Refuses a peer this host has not paired with. Reachability is not
    /// authority, and a blob hash names bytes rather than a right to them; the
    /// paired set is what says whose advertisement this device will act on.
    pub async fn fetch_blob(
        &self,
        node: [u8; 32],
        blob: [u8; 32],
    ) -> Result<(), PersonalSyncHostError> {
        let hash = BlobHash::from_bytes(blob);
        let lease = BlobLease::new(self.blob_scope, PERSONAL_FETCH_LEASE, hash.as_bytes())
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        let peer = PeerID::from_bytes(&node)
            .map_err(|error| PersonalSyncHostError::Transport(format!("peer node id: {error}")))?;
        if !self.is_paired(&peer).await {
            return Err(PersonalSyncHostError::Transport(format!(
                "{} is not a paired device of this graph",
                short_hex(&node)
            )));
        }
        if self
            .blob_authority
            .retaining_scopes(hash)
            .contains(&self.blob_scope)
            && self
                .blobs
                .has(hash)
                .await
                .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?
        {
            self.blobs
                .lease(&lease, hash)
                .await
                .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
            self.blob_authority.retain(self.blob_scope, hash);
            return Ok(());
        }
        // The lease is taken with the fetch, not after it: a collecting store
        // could take untagged bytes in between (long-runs D10).
        self.blobs
            .fetch_from_named(
                self.network.carrier().as_ref(),
                peer,
                hash,
                lease.as_bytes(),
            )
            .await
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        self.blobs
            .flush()
            .await
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        self.blob_authority.retain(self.blob_scope, hash);
        tracing::info!(
            peer = %short_hex(&node),
            blob = %short_hex(&blob),
            "fetched a blob from a paired device"
        );
        Ok(())
    }

    /// Whether this peer is one this host has been told to reach for this
    /// graph. `known_peers` is the live view, so a device paired since open
    /// counts without a restart.
    ///
    /// A transport that cannot answer is treated as "not paired": refusing a
    /// fetch is recoverable, fetching from an unverified peer is not.
    async fn is_paired(&self, peer: &PeerID) -> bool {
        match self.known_peers().await {
            Ok(peers) => peers.iter().any(|known| &known.peer == peer),
            Err(error) => {
                tracing::warn!(%error, "could not list paired devices; refusing the fetch");
                false
            },
        }
    }

    /// Hold bytes for `container`, and tell the graph this device has them.
    ///
    /// The observation names this device by its per-graph node id rather than
    /// a human label, because the only consumer that matters is a sibling
    /// deciding whom to dial, and a label is not dialable. The label a person
    /// reads belongs to the paired-device record, which already carries one.
    ///
    /// Flushes before authoring, so the claim is never published ahead of the
    /// bytes it promises.
    pub async fn stage_blob(
        &self,
        container: Uuid,
        bytes: Vec<u8>,
    ) -> Result<[u8; 32], PersonalSyncHostError> {
        if !self.serves_blobs().await {
            return Err(PersonalSyncHostError::Transport(
                "blob availability is disabled".into(),
            ));
        }
        let blob = self.pin_origin(container, bytes).await?;
        self.author(vec![PersonalGraphEvent::ObserveBlobAvailability {
            observation: incipit_session::personal_sync::BlobAvailabilityObservation {
                record_id: Uuid::new_v4(),
                container_id: container,
                blob,
                device: hex(&self.node_id()),
                available: true,
                at_ms: now_ms(),
            },
        }])
        .await?;
        tracing::info!(
            blob = %short_hex(&blob),
            container = %container,
            "staged a blob and advertised it to paired devices"
        );
        Ok(blob)
    }

    /// Commit the retaining lease before disclosing its hash. A domain
    /// record carries its own origin, independent of personal transfers.
    async fn pin_origin(
        &self,
        container: Uuid,
        bytes: Vec<u8>,
    ) -> Result<[u8; 32], PersonalSyncHostError> {
        let lease = BlobLease::new(self.blob_scope, PERSONAL_STAGE_LEASE, container.as_bytes())
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        let hash = self
            .blobs
            .put_bytes_leased(bytes, &lease)
            .await
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        self.blobs
            .flush()
            .await
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        self.blob_authority.retain(self.blob_scope, hash);
        Ok(hash.to_bytes())
    }

    /// Devices the graph says currently hold `blob`, newest observation first.
    ///
    /// Only entries naming a dialable node id are returned. An observation
    /// written before devices identified themselves this way carries a human
    /// label, which cannot be dialed and is dropped here rather than surfacing
    /// as a peer that never answers.
    pub async fn blob_holders(
        &self,
        blob: [u8; 32],
    ) -> Result<Vec<[u8; 32]>, PersonalSyncHostError> {
        let projection = self
            .replica
            .lock()
            .await
            .projection_with(&IncipitFold)
            .await?;
        let Some(current) = projection.available_blobs.get(&blob) else {
            return Ok(Vec::new());
        };
        // The projection orders observations oldest first and resolves withdrawals
        // for each (blob, device). Only current holders can supply the body.
        let mut holders = Vec::new();
        for observation in projection
            .blob_availability
            .iter()
            .rev()
            .filter(|observation| {
                observation.blob == blob
                    && observation.available
                    && current.contains(&observation.device)
            })
        {
            let Ok(node) = parse_node_id(&observation.device) else {
                continue;
            };
            if node != self.node_id() && !holders.contains(&node) {
                holders.push(node);
            }
        }
        Ok(holders)
    }

    /// Fetch `blob` from whichever paired device advertised holding it.
    ///
    /// Tries holders newest-observation first and stops at the first success,
    /// so a device that has since gone offline costs a dial rather than the
    /// transfer. Returns the node that supplied the bytes.
    pub async fn fetch_blob_by_availability(
        &self,
        blob: [u8; 32],
    ) -> Result<[u8; 32], PersonalSyncHostError> {
        let hash = BlobHash::from_bytes(blob);
        if self
            .blob_authority
            .retaining_scopes(hash)
            .contains(&self.blob_scope)
            && self
                .blobs
                .has(hash)
                .await
                .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?
        {
            return Ok(self.node_id());
        }
        let holders = self.blob_holders(blob).await?;
        if holders.is_empty() {
            return Err(PersonalSyncHostError::Transport(format!(
                "no paired device has advertised blob {}",
                short_hex(&blob)
            )));
        }
        let mut last = None;
        for node in &holders {
            match self.fetch_blob(*node, blob).await {
                Ok(()) => return Ok(*node),
                Err(error) => {
                    tracing::warn!(
                        peer = %short_hex(node),
                        blob = %short_hex(&blob),
                        %error,
                        "a device that advertised this blob did not supply it"
                    );
                    last = Some(error);
                },
            }
        }
        Err(last.unwrap_or_else(|| {
            PersonalSyncHostError::Transport(format!("blob {} is unreachable", short_hex(&blob)))
        }))
    }

    pub async fn roster(&self) -> SyncRoster {
        self.replica.lock().await.roster().clone()
    }

    /// Replace the set of roots admitted to write this graph.
    ///
    /// The authority half of [`pair_node`](Self::pair_node). Reachability
    /// without admission is a device that connects and has everything it sends
    /// refused, so the two must move together.
    /// Intake and projection use this same roster under the replica mutex.
    /// A blocked or cancelled update cannot change one ahead of the other.
    pub async fn set_roster(&self, roster: SyncRoster) {
        let mut replica = self.replica.lock().await;
        replica.set_roster(roster.clone());
        // The door takes it under the same lock, and a dropped persona's
        // sessions close (D57).
        if self.door.set_roster(roster) {
            self.joined.rejudge();
        }
    }

    pub fn sync_status(&self) -> SyncStatus {
        self.joined.sync_status()
    }

    /// This device's stable per-graph node id: what a peer stores to pair with
    /// it. Survives restarts, unlike [`ticket`](Self::ticket).
    pub fn node_id(&self) -> [u8; 32] {
        self.network.local_peer_id().to_bytes()
    }

    /// Tag another device onto this graph's overlay on the live transport, so
    /// pairing takes effect without restarting the resident host.
    pub async fn pair_node(&self, node_id: [u8; 32]) -> Result<(), PersonalSyncHostError> {
        self.network
            .add_peer(node_id)
            .await
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        let topics = self.sibling_topics.lock().await;
        if !topics.is_empty() {
            self.add_topics(node_id, &topics).await?;
        }
        self.blob_authority.allow_reader(self.blob_scope, node_id);
        Ok(())
    }

    /// Drop a device from this graph's overlay on the live transport.
    ///
    /// The peer stays in the address book, so re-pairing later does not have
    /// to rediscover it. Only its membership of this graph goes.
    pub async fn unpair_node(&self, node_id: [u8; 32]) -> Result<(), PersonalSyncHostError> {
        self.network
            .remove_peer(node_id)
            .await
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        let peer = PeerID::from_bytes(&node_id)
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        let topics = self.sibling_topics.lock().await;
        for topic in topics.iter() {
            self.network
                .overlay()
                .remove_topic(peer, *topic)
                .await
                .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        }
        self.blob_authority.deny_reader(self.blob_scope, &node_id);
        Ok(())
    }

    /// Which devices the transport currently associates with this graph.
    ///
    /// Pairing records identity; this reports reachability, which is the fact
    /// a peer id cannot carry on its own.
    pub async fn known_peers(&self) -> Result<Vec<KnownPeer>, PersonalSyncHostError> {
        self.network
            .known_peers()
            .await
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))
    }

    pub async fn ticket(&self) -> Result<String, PersonalSyncHostError> {
        self.network
            .ticket()
            .await
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))
    }

    /// Where the endpoint currently believes `node` lives, as a ticket, if it
    /// holds any addresses for it. The value the cached-address rung persists.
    pub async fn peer_ticket(
        &self,
        node: [u8; 32],
    ) -> Result<Option<String>, PersonalSyncHostError> {
        self.network
            .peer_ticket(node)
            .await
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))
    }

    /// Every address the endpoint holds for `node`, with which ones carry
    /// traffic now: the readable current path a device directory reports.
    pub async fn peer_paths(
        &self,
        node: [u8; 32],
    ) -> Result<Vec<transport::PeerPath>, PersonalSyncHostError> {
        self.network
            .peer_paths(node)
            .await
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))
    }

    pub async fn author(
        &self,
        events: Vec<PersonalGraphEvent>,
    ) -> Result<(), PersonalSyncHostError> {
        let operation = self.replica.lock().await.author(events).await?;
        self.joined.publish(operation)?;
        Ok(())
    }

    /// Whether this host can advertise bytes to its paired devices.
    ///
    /// Staging without it holds bytes no sibling can learn to ask for, so
    /// callers that are about to move bytes check this first.
    pub async fn serves_blobs(&self) -> bool {
        self.replica.lock().await.serves_blob_availability()
    }

    /// Whether this device writes the graph listed under its persona; false
    /// only for a test's older-build attested device (D58).
    pub fn is_listed(&self) -> bool {
        self.listed_writer.is_some()
    }

    /// The writer whose key signs this graph's log, when listed; it signs
    /// the graph's inference journal too (D76).
    pub fn listed_writer(&self) -> Option<&stickleback::Writer> {
        self.listed_writer.as_ref()
    }

    /// Whether this device can read sealed operations on this graph.
    pub async fn is_keyed(&self) -> bool {
        self.key_group.lock().await.is_keyed()
    }

    /// Whether some device has already created this graph's key group.
    ///
    /// Read off the lane rather than from local state, because the question is
    /// about the graph and not about this device. A device that can see a
    /// group must wait to be added rather than starting a second one: two
    /// groups on one graph cannot read each other, and nothing on the lane
    /// would say which was meant.
    pub async fn key_group_exists(&self) -> Result<bool, PersonalSyncHostError> {
        let steps = {
            let replica = self.replica.lock().await;
            incipit_session::personal_sync::key_agreement(&replica.sync_store(), self.graph).await?
        };
        Ok(steps.iter().any(|step| {
            matches!(
                step.step,
                incipit_session::personal_sync::KeyAgreementEvent::Dispatch(_)
            )
        }))
    }

    /// Who this device believes is currently in the graph's key group.
    pub async fn key_group_members(
        &self,
    ) -> Result<Vec<stickleback::GroupRecipientId>, PersonalSyncHostError> {
        self.key_group.lock().await.members().map_err(key_error)
    }

    /// Turn encryption on for this graph, with this device as first member.
    ///
    /// Explicit because it cannot be undone by another device: two devices
    /// creating independently would produce two groups on one graph, each
    /// unable to read the other.
    ///
    /// Siblings do not become readable by this alone. Each is added once its
    /// pre-key has reached this device, which [`key_paired_devices`] does.
    ///
    /// [`key_paired_devices`]: Self::key_paired_devices
    pub async fn enable_encryption(&self) -> Result<(), PersonalSyncHostError> {
        // Two facts, not one. The dispatch is the crypto; the admit is the
        // intent every device folds. Naming itself here is what makes the
        // creator a reader by record rather than by accident of being the
        // first to say anything, so reconciliation has a reason to keep it
        // seated and later readers have someone whose authority they inherit.
        self.author_key_change(|group| {
            Ok((
                vec![
                    group.create()?,
                    PersonalGraphEvent::AdmitReader {
                        root: self.own_root,
                        label: "this device".to_string(),
                    },
                ],
                (),
            ))
        })
        .await?;
        tracing::info!(graph = %hex(&self.graph), "encryption is on for this graph");
        Ok(())
    }

    /// Read the lane's key agreement and act on it.
    ///
    /// Two things at once, because they are the same pass: learn epochs this
    /// device has been given, and add any device whose pre-key has arrived and
    /// which is not a member yet. Returns how many devices it added.
    pub async fn key_paired_devices(&self) -> Result<usize, PersonalSyncHostError> {
        self.seat_from_retiring().await?;
        // Match author_key_change's lock order: group, then replica. Keep the
        // roster stable through the decision to absorb a peer's key agreement.
        let (steps, writers, keyed) = {
            let mut group = self.key_group.lock().await;
            let replica = self.replica.lock().await;
            let store = replica.sync_store();
            let steps = incipit_session::personal_sync::key_agreement(&store, self.graph).await?;
            let writers = incipit_session::personal_sync::graph_writers(&store, self.graph).await?;
            group
                .absorb_admitted(&steps, replica.roster(), &writers)
                .map_err(key_error)?;
            (steps, writers, group.is_keyed())
        };
        self.refresh_keyring().await?;

        // Only a seated device can change seats, so an unkeyed one stops here
        // rather than reporting a failure: waiting is its ordinary state.
        if !keyed {
            return Ok(0);
        }

        // Reconcile toward the reader set rather than replay commands. The
        // set is folded from the lane, so every device works from the same
        // one; that is what stops two devices undoing each other, one seating
        // a device the other just retired, each doing as it was told.
        //
        // Idempotent by construction. Running it twice changes nothing, and
        // running it in a different order reaches the same place, so no device
        // has to see the lane's events in any particular sequence.
        let readers = {
            let replica = self.replica.lock().await;
            replica.projection_with(&IncipitFold).await?.readers
        };
        let seated = self.key_group_members().await?;
        let mine = self.key_group.lock().await.member();
        // Both loops below cross between roots and seats, once per seat and
        // once per reader. Resolve the lane once here rather than per query.
        let prekeys = Seats::read(self.graph, &steps, &writers);

        let mut changes = 0;
        for &member in &seated {
            if member == mine {
                continue;
            }
            // A seat whose root the graph no longer admits, or which no
            // pre-key on the lane accounts for, is a seat nothing justifies;
            // so is a listed seat whose writer the documents dropped (D78),
            // and an attested seat its root's listed seat replaced (D85).
            let justified = prekeys
                .standing(&member, &seated)
                .is_some_and(|root| readers.contains_key(&root));
            if justified {
                continue;
            }
            let turned = self
                .author_key_change(|group| Ok((group.remove_and_rotate(member)?, true)))
                .await?;
            changes += usize::from(turned);
        }

        // Each device of an admitted root, attested or listed (D78). A root
        // with none is admitted and not yet published: ordinary for a device
        // paired a moment ago; it seats itself on a later pass.
        for member in readers
            .keys()
            .flat_map(|root| prekeys.seats_of(root, &seated))
        {
            if member == mine {
                continue;
            }
            let seated = self
                .author_key_change(|group| {
                    if group.has_member(member)? {
                        return Ok((Vec::new(), false));
                    }
                    Ok((vec![group.add(member)?], true))
                })
                .await?;
            changes += usize::from(seated);
        }
        if changes > 0 {
            tracing::info!(
                changes,
                readers = readers.len(),
                graph = %hex(&self.graph),
                "brought the key group in line with the graph's reader set"
            );
        }
        Ok(changes)
    }

    /// While this device's listed seat waits for the key, its old attested
    /// seat, if a member, seats it (D85). The reconciliation after removes
    /// the old seat with a key turn; its state stays, unopened, for history.
    async fn seat_from_retiring(&self) -> Result<(), PersonalSyncHostError> {
        let mut retiring = self.retiring.lock().await;
        let Some(old) = retiring.as_mut() else {
            return Ok(());
        };
        let (mine, keyed) = {
            let group = self.key_group.lock().await;
            (group.member(), group.is_keyed())
        };
        if keyed {
            *retiring = None;
            return Ok(());
        }
        let (steps, writers, roster) = {
            let replica = self.replica.lock().await;
            let store = replica.sync_store();
            let steps = incipit_session::personal_sync::key_agreement(&store, self.graph).await?;
            let writers = incipit_session::personal_sync::graph_writers(&store, self.graph).await?;
            (steps, writers, replica.roster().clone())
        };
        old.absorb_admitted(&steps, &roster, &writers)
            .map_err(key_error)?;
        let admitted = Seats::read(self.graph, &steps, &writers)
            .root_of(&mine)
            .is_some_and(|root| roster.admits(&root));
        if !admitted || !old.is_keyed() || old.has_member(mine).map_err(key_error)? {
            return Ok(());
        }
        let checkpoint = old.checkpoint().map_err(key_error)?;
        let added = old.add(mine).map_err(key_error)?;
        if let Err(error) = self.author(vec![added]).await {
            if let Err(rollback) = old.restore(&checkpoint) {
                return Err(PersonalSyncHostError::Transport(format!(
                    "{error}; old seat's rollback also failed: {rollback}"
                )));
            }
            return Err(error);
        }
        tracing::info!(graph = %hex(&self.graph), "this device's old seat seated its listed seat");
        Ok(())
    }

    /// Drop a device from the key group and turn the epoch.
    ///
    /// Called by unpair, so the departed device reads nothing written after it
    /// left. What it could already read stays readable to it; no scheme can
    /// take that back.
    pub async fn revoke_device_keys(
        &self,
        member: stickleback::GroupRecipientId,
    ) -> Result<(), PersonalSyncHostError> {
        self.revoke_device_keys_if_present(member).await?;
        Ok(())
    }

    async fn revoke_device_keys_if_present(
        &self,
        member: stickleback::GroupRecipientId,
    ) -> Result<bool, PersonalSyncHostError> {
        let removed = self
            .author_key_change(|group| {
                if !group.has_member(member)? {
                    return Ok((Vec::new(), false));
                }
                Ok((group.remove_and_rotate(member)?, true))
            })
            .await?;
        if removed {
            tracing::info!(graph = %hex(&self.graph), "removed a device and turned the epoch");
        }
        Ok(removed)
    }

    /// Name a persona root as a reader of this graph.
    ///
    /// Intent only. The seat follows on the next reconciliation, here and on
    /// every other device, because they all fold the same set.
    pub async fn admit_reader(
        &self,
        root: [u8; 32],
        label: impl Into<String>,
    ) -> Result<(), PersonalSyncHostError> {
        self.author(vec![PersonalGraphEvent::AdmitReader {
            root,
            label: label.into(),
        }])
        .await
    }

    /// Withdraw a persona root's readership.
    ///
    /// This is the whole of revocation now. It removes no seat and turns no
    /// epoch; it states that the root is no longer a reader, and every keyed
    /// device reconciles to that on its own. Which device the unpair was typed
    /// on stops mattering, and so does whether that device holds a key.
    pub async fn retire_reader(&self, root: [u8; 32]) -> Result<(), PersonalSyncHostError> {
        self.author(vec![PersonalGraphEvent::RetireReader { root }])
            .await
    }

    /// Apply one group mutation only if its corresponding lane events author.
    ///
    /// GroupSession persists eagerly so a crash cannot forget secret state.
    /// That means a lane write failure must restore the previous sealed state;
    /// otherwise the next poll sees an already-applied local transition and has
    /// nothing it can publish to make the rest of the graph agree.
    async fn author_key_change<T>(
        &self,
        change: impl FnOnce(&mut GraphKeyGroup) -> Result<(Vec<PersonalGraphEvent>, T), GraphKeyError>,
    ) -> Result<T, PersonalSyncHostError> {
        let mut group = self.key_group.lock().await;
        let checkpoint = group.checkpoint().map_err(key_error)?;
        let (events, value) = match change(&mut group) {
            Ok(change) => change,
            Err(error) => {
                let original = error.to_string();
                if let Err(rollback) = group.restore(&checkpoint) {
                    return Err(PersonalSyncHostError::Transport(format!(
                        "{original}; key-state rollback also failed: {rollback}"
                    )));
                }
                return Err(key_error(error));
            },
        };
        if events.is_empty() {
            return Ok(value);
        }

        #[cfg(test)]
        let authored = if self
            .fail_next_key_author
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            Err(PersonalSyncHostError::Transport(
                "injected key-event author failure".into(),
            ))
        } else {
            self.author(events).await
        };
        #[cfg(not(test))]
        let authored = self.author(events).await;

        if let Err(error) = authored {
            let original = error.to_string();
            if let Err(rollback) = group.restore(&checkpoint) {
                return Err(PersonalSyncHostError::Transport(format!(
                    "{original}; key-state rollback also failed: {rollback}"
                )));
            }
            return Err(error);
        }
        drop(group);
        self.refresh_keyring().await?;
        Ok(value)
    }

    /// Put the current keyring where the replica and intake will find it.
    async fn refresh_keyring(&self) -> Result<(), PersonalSyncHostError> {
        let (keyring, members, mine) = {
            let group = self.key_group.lock().await;
            (
                group.keyring().map_err(key_error)?,
                group.members().map_err(key_error)?,
                group.member(),
            )
        };
        let (seats, writers) = {
            let store = self.replica.lock().await.sync_store();
            let steps = incipit_session::personal_sync::key_agreement(&store, self.graph).await?;
            let writers = incipit_session::personal_sync::graph_writers(&store, self.graph).await?;
            (Seats::read(self.graph, &steps, &writers), writers)
        };
        let (current_roots, historical_roots) =
            sealing_roots(&seats, &members, mine, self.own_root);
        if let Some(keyring) = keyring.clone() {
            self.replica.lock().await.set_keyring(keyring);
        }
        *self.keys.write().await = keyring.clone();
        let mut state = self.seals.0.write().unwrap();
        // Reuse this very keyring, including its retained epochs. No parallel
        // group engine or copied private identity is created for sibling lanes.
        let changed = state.keys.as_ref().map(|keys| keys.epoch_ids())
            != keyring.as_ref().map(|keys| keys.epoch_ids());
        state.keys = keyring;
        let can_write = state.keys.is_some() && members.contains(&mine);
        let relisted = !state.writers.device_texts().eq(writers.device_texts());
        if changed
            || relisted
            || state.can_write != can_write
            || state.current_roots != current_roots
            || state.historical_roots != historical_roots
        {
            state.revision = state.revision.wrapping_add(1);
        }
        state.can_write = can_write;
        state.current_roots = current_roots;
        state.historical_roots = historical_roots;
        state.writers = writers;
        Ok(())
    }

    /// Transfers waiting for this device, oldest first, plus the ones it sent.
    ///
    /// Reads the projection, so an offer addressed elsewhere is absent here
    /// even though this device holds the operation that carries it. That is a
    /// display boundary, not a confidentiality one: the personal lane is
    /// plaintext to every device the roster admits.
    pub async fn offers(&self) -> Result<Vec<TransferOfferV1>, PersonalSyncHostError> {
        let projection = self
            .replica
            .lock()
            .await
            .projection_with(&IncipitFold)
            .await?;
        Ok(offers_in(&projection))
    }

    /// Leave live sync and wait until the durable store can be reopened.
    pub async fn close(self) -> Result<(), PersonalSyncHostError> {
        let store_path = self.store_path.clone();
        self.joined.leave_and_wait().await?;
        self.network
            .close()
            .await
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        drop(self.network);
        drop(self.replica);
        if self.owns_blob_store {
            self.blobs
                .shutdown()
                .await
                .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
        }

        let mut last_error = None;
        // Ten seconds rather than one. An attached sibling lane (carriage)
        // holds endpoint clones whose space sync tasks shut down asynchronously
        // after drop, and until they do the graph store's final release can
        // lag; one second was calibrated for the single-lane host.
        for _ in 0..500 {
            match RedbBackend::open(&store_path) {
                Ok(probe) => {
                    drop(probe);
                    return Ok(());
                },
                Err(error) => last_error = Some(error),
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        Err(PersonalSyncHostError::Store(
            last_error.expect("the close probe ran at least once"),
        ))
    }

    /// Public, read-only cards added to the already-admitted device surface.
    pub async fn supplemental_cards(&self) -> Result<Vec<SupplementalCard>, PersonalSyncHostError> {
        let projection = self
            .replica
            .lock()
            .await
            .projection_with(&IncipitFold)
            .await?;
        let mut cards = vec![SupplementalCard {
            adapter: "graphshell.personal-sync".into(),
            source_id: hex(&self.graph),
            card: PortableCardV1 {
                title: "Personal graph sync".into(),
                values: vec![
                    value("Graph", hex(&self.graph)),
                    value("Nodes", projection.graph.node_count().to_string()),
                    value("Relations", projection.graph.edge_count().to_string()),
                    value(
                        "Access records",
                        projection.access_records.len().to_string(),
                    ),
                    value(
                        "Blob observations",
                        projection.blob_availability.len().to_string(),
                    ),
                    value("Conflicts", projection.conflicts.len().to_string()),
                    value("Pending history", projection.pending.len().to_string()),
                ],
                badges: vec!["Durable".into(), "Personae admitted".into()],
                media: Vec::new(),
            },
            actions: Vec::new(),
        }];

        let offers = offers_in(&projection);
        let mut nodes = projection
            .graph
            .nodes()
            .map(|(_, node)| node)
            .collect::<Vec<_>>();
        nodes.sort_by_key(|node| node.id);
        for node in nodes.into_iter().take(MAX_NODE_CARDS) {
            // A receipt carries its whole story in facets, so the generic
            // node card below would render it as a title and an address and
            // drop every fact that makes it evidence. Ask the receipts module
            // for its own shape first.
            let facet_of = |facet: &str| {
                projection
                    .graph
                    .facets()
                    .get(&node.id, &periplus::FacetId::new(facet))
            };
            let run = facet_of(crate::sync::receipts::FACET_RUN);
            if let Some(card) = crate::sync::receipts::receipt_card(
                &node.title,
                &node.url(),
                run,
                facet_of(crate::sync::receipts::FACET_ARTIFACTS),
            ) {
                cards.push(SupplementalCard {
                    adapter: "graphshell.receipt".into(),
                    source_id: node.id.to_string(),
                    card,
                    // Nothing to act on: a receipt records what already
                    // happened, and re-running it is a thing you do at the
                    // machine, not from a card.
                    actions: Vec::new(),
                });
                continue;
            }

            let mut tags = projection
                .graph
                .get_node_key_by_id(node.id)
                .and_then(|key| projection.graph.node_content_tags(key))
                .unwrap_or_default()
                .into_iter()
                .collect::<Vec<_>>();
            tags.sort();
            cards.push(SupplementalCard {
                adapter: "mere.graph".into(),
                source_id: node.id.to_string(),
                card: PortableCardV1 {
                    title: if node.title.is_empty() {
                        node.url().to_string()
                    } else {
                        node.title.clone()
                    },
                    values: vec![
                        value("Address", node.url()),
                        value(
                            "Tags",
                            if tags.is_empty() {
                                "none".into()
                            } else {
                                tags.join(", ")
                            },
                        ),
                    ],
                    badges: vec!["Synced graph node".into()],
                    media: Vec::new(),
                },
                // A waiting transfer is the one graph node a person can act
                // on: everything else here is a view of state that already
                // happened. The transfer id is bound into the payload, so the
                // decision names one transfer rather than "the" transfer.
                actions: offers
                    .iter()
                    .find(|offer| offer.transfer_id == node.id)
                    .map(|offer| {
                        vec![IdentityProjectionAction {
                            intent: TRANSFER_ACCEPT_INTENT,
                            schema: TRANSFER_ACCEPT_SCHEMA,
                            label: "Accept transfer",
                            // `payload` pre-binds fields for the *native*
                            // identity UI. The browser composes this one from
                            // the form below, so pre-binding here would be a
                            // value nothing reads.
                            payload: None,
                            native_only: true,
                            // One field, one advertised choice: this card's
                            // transfer. The id has to travel as an advertised
                            // value because that is the only thing the bridge
                            // will put in a payload, and a decision that does
                            // not name its transfer is ambiguous the moment
                            // two are waiting.
                            input_form: Some(
                                ActionFormV1::new(TRANSFER_ACCEPT_SCHEMA).with_field(
                                    ActionFormFieldV1::choice(
                                        "transfer_id",
                                        "Transfer",
                                        [ActionFormChoiceV1::new(
                                            offer.transfer_id.to_string(),
                                            format!(
                                                "{} object(s), {} blob(s)",
                                                offer.nodes, offer.blobs
                                            ),
                                        )],
                                    )
                                    .with_description(
                                        "Confirm which waiting transfer to bring onto this device.",
                                    ),
                                ),
                            ),
                        }]
                    })
                    .unwrap_or_default(),
            });
        }

        // One pass over the observation log instead of a filter-scan per blob:
        // every observation names exactly one blob, so tallying once answers
        // every card below without re-walking the log for each of them.
        let mut observed_times = BTreeMap::<[u8; 32], usize>::new();
        for observation in &projection.blob_availability {
            *observed_times.entry(observation.blob).or_default() += 1;
        }

        for (blob, devices) in &projection.available_blobs {
            cards.push(SupplementalCard {
                adapter: "graphshell.blob-availability".into(),
                source_id: hex(blob),
                card: PortableCardV1 {
                    title: format!("Blob {}", short_hex(blob)),
                    values: vec![
                        value(
                            "Available on",
                            devices.iter().cloned().collect::<Vec<_>>().join(", "),
                        ),
                        value(
                            "Observations",
                            observed_times
                                .get(blob)
                                .copied()
                                .unwrap_or_default()
                                .to_string(),
                        ),
                    ],
                    badges: vec![
                        "Availability only".into(),
                        "Bytes stay out of graph sync".into(),
                    ],
                    media: Vec::new(),
                },
                actions: Vec::new(),
            });
        }

        Ok(cards)
    }
}

/// Admit and insert under the same roster authoring and projection use. The
/// guard stays held across store work so a pending update cannot overtake it.
async fn accept_incoming(
    replica: &Mutex<PersonalGraphReplica<RedbBackend>>,
    keys: &RwLock<Option<Arc<DataKeyring>>>,
    graph: [u8; 32],
    operation: &p2panda_core::Operation<PersonalGraphExt>,
) -> Result<bool, stickleback::ProcessError> {
    let replica = replica.lock().await;
    // Read live intake keys separately from the replica's retained history
    // keys, so admission sees current key state while projection keeps history.
    let keyring = keys.read().await.clone();
    accept_into(
        &replica.sync_store(),
        graph,
        replica.roster(),
        keyring.as_ref(),
        operation,
    )
    .await
}

fn value(label: impl Into<String>, value: impl Into<String>) -> CardValueV1 {
    CardValueV1 {
        label: label.into(),
        value: value.into(),
    }
}

fn key_error(error: GraphKeyError) -> PersonalSyncHostError {
    PersonalSyncHostError::Transport(error.to_string())
}

fn hex(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn short_hex(bytes: &[u8; 32]) -> String {
    hex(bytes)[..12].to_string()
}

#[cfg(test)]
#[path = "personal_sync_host/roster_tests.rs"]
mod roster_tests;

#[cfg(test)]
#[path = "personal_sync_host/door_tests.rs"]
mod door_tests;

#[cfg(test)]
#[path = "personal_sync_host/listed_tests.rs"]
mod listed_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use incipit_session::transfer_offer::TRANSFER_OFFER_FACET;
    use personae::{IdentityProvider, InMemoryProvider};
    use uuid::Uuid;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn resident_host_reopens_and_projects_public_cards() {
        let directory = tempfile::tempdir().unwrap();
        let identity = InMemoryProvider::from_seed([0x61; 32]);
        let graph = [0x62; 32];
        let config = || PersonalSyncHostConfig {
            graph,
            store_path: directory.path().join("resident.redb"),
            roster: SyncRoster::new([identity.master_public_key().to_bytes()]),
            selection: SyncSelection::default().with_blob_availability(true),
            peer_tickets: Vec::new(),
            peer_hints: Vec::new(),
            paired_nodes: Vec::new(),
            relay_urls: Vec::new(),
            bind: transport::BindIps::LOOPBACK,
            mdns: None,
        };
        let node = Uuid::from_u128(0x63);

        let host = PersonalSyncHost::open_for(&identity, config()).await.unwrap();
        // The config's loopback bind reaches the endpoint (long-runs L2).
        let sockets = host.network.carrier().bound_sockets();
        assert!(
            !sockets.is_empty() && sockets.iter().all(|s| s.ip().is_loopback()),
            "a loopback sync host holds {sockets:?}"
        );
        host.author(vec![
            PersonalGraphEvent::AddNode {
                id: node,
                address: "https://resident.test/".into(),
                title: "Resident graph node".into(),
            },
            PersonalGraphEvent::ObserveBlobAvailability {
                observation: incipit_session::personal_sync::BlobAvailabilityObservation {
                    record_id: Uuid::from_u128(0x64),
                    container_id: node,
                    blob: [0x65; 32],
                    device: "resident-device".into(),
                    available: true,
                    at_ms: 1,
                },
            },
        ])
        .await
        .unwrap();
        let cards = host.supplemental_cards().await.unwrap();
        assert!(
            cards
                .iter()
                .any(|card| card.card.title == "Resident graph node")
        );
        assert!(
            cards
                .iter()
                .any(|card| card.card.title.starts_with("Blob "))
        );
        let node_id = host.node_id();
        host.close().await.unwrap();

        let reopened = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            PersonalSyncHost::open_for(&identity, config()),
        )
        .await
        .expect("closing an owned host must release its blob store for reopening")
        .unwrap();
        let cards = reopened.supplemental_cards().await.unwrap();
        assert!(
            cards
                .iter()
                .any(|card| card.card.title == "Resident graph node")
        );
        assert_eq!(
            reopened.node_id(),
            node_id,
            "the node id must survive a restart: pairing persists it, and a \
             peer that stored it has no other way back to this device"
        );
        reopened.close().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn failed_private_open_releases_its_store_for_retry() {
        let directory = tempfile::tempdir().unwrap();
        let identity = InMemoryProvider::from_seed([0x68; 32]);
        let config = |peer_tickets| PersonalSyncHostConfig {
            graph: [0x69; 32],
            store_path: directory.path().join("retry.redb"),
            roster: SyncRoster::new([identity.master_public_key().to_bytes()]),
            selection: SyncSelection::default(),
            peer_tickets,
            peer_hints: Vec::new(),
            paired_nodes: Vec::new(),
            relay_urls: Vec::new(),
            bind: transport::BindIps::LOOPBACK,
            mdns: None,
        };
        for _ in 0..2 {
            let result = tokio::time::timeout(
                std::time::Duration::from_secs(30),
                PersonalSyncHost::open_for(&identity, config(vec!["invalid ticket".into()])),
            )
            .await
            .expect("a failed private open must release its blob store for retry");
            assert!(matches!(result, Err(PersonalSyncHostError::Transport(_))));
        }
        let host = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            PersonalSyncHost::open_for(&identity, config(Vec::new())),
        )
        .await
        .expect("a corrected configuration must open after refusal")
        .unwrap();
        host.close().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn closing_a_lane_preserves_the_process_owned_blob_store() {
        let directory = tempfile::tempdir().unwrap();
        let identity = InMemoryProvider::from_seed([0x66; 32]);
        let blob_root = directory.path().join("shared-blobs");
        let blobs = Arc::new(BlobStore::open(&blob_root).await.unwrap());
        let host = PersonalSyncHost::open_for_with_blob_custody(
            &identity,
            PersonalSyncHostConfig {
                graph: [0x67; 32],
                store_path: directory.path().join("lane.redb"),
                roster: SyncRoster::new([identity.master_public_key().to_bytes()]),
                selection: SyncSelection::default(),
                peer_tickets: Vec::new(),
                peer_hints: Vec::new(),
                paired_nodes: Vec::new(),
                relay_urls: Vec::new(),
                bind: transport::BindIps::LOOPBACK,
                mdns: None,
            },
            blobs.clone(),
            BlobReadAuthorizer::new(),
        )
        .await
        .unwrap();
        host.close().await.unwrap();
        let payload = b"the process still owns this store".to_vec();
        let hash = blobs.put_bytes(payload.clone()).await.unwrap();
        assert_eq!(
            blobs.get_bytes(hash).await.unwrap().as_ref(),
            payload.as_slice()
        );
        blobs.shutdown().await.unwrap();
        drop(blobs);
        let reopened = BlobStore::open(&blob_root).await.unwrap();
        assert_eq!(
            reopened.get_bytes(hash).await.unwrap().as_ref(),
            payload.as_slice()
        );
        reopened.shutdown().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_paired_node_id_is_tagged_onto_the_overlay_without_an_address() {
        let directory = tempfile::tempdir().unwrap();
        let identity = InMemoryProvider::from_seed([0x71; 32]);
        let graph = [0x72; 32];
        // The peer's node id alone, with no ticket and so no address. This is
        // the whole point of pairing on node id: mDNS supplies the address
        // later, so opening must not require one now.
        let peer_node = InMemoryProvider::from_seed([0x73; 32])
            .master_public_key()
            .to_bytes();

        let host = PersonalSyncHost::open_for(
            &identity,
            PersonalSyncHostConfig {
                graph,
                store_path: directory.path().join("paired.redb"),
                roster: SyncRoster::new([identity.master_public_key().to_bytes(), peer_node]),
                selection: SyncSelection::default(),
                peer_tickets: Vec::new(),
                peer_hints: Vec::new(),
                paired_nodes: vec![peer_node],
                relay_urls: Vec::new(),
                bind: transport::BindIps::LOOPBACK,
                mdns: None,
            },
        )
        .await
        .unwrap();

        assert_ne!(
            host.node_id(),
            peer_node,
            "the host's own node id is derived per graph, so it must not \
             collide with a roster root"
        );
        host.close().await.unwrap();
    }

    /// S1: bytes staged on one device are fetched, byte-identical, by a paired
    /// sibling that learned of them only through the graph.
    ///
    /// Two hosts on one graph, paired by node id. The source stages bytes; the
    /// destination is told nothing but the hash, resolves the holder from the
    /// replicated availability record, and fetches over the same endpoint the
    /// graph syncs on.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_staged_blob_is_fetched_by_a_paired_device_from_the_graph_alone() {
        let directory = tempfile::tempdir().unwrap();
        let graph = [0x81; 32];
        let source_identity = InMemoryProvider::from_seed([0x82; 32]);
        let destination_identity = InMemoryProvider::from_seed([0x83; 32]);
        let roster = SyncRoster::new([
            source_identity.master_public_key().to_bytes(),
            destination_identity.master_public_key().to_bytes(),
        ]);
        let container = Uuid::from_u128(0x84);
        let payload = b"the bytes that have to cross a real endpoint".to_vec();

        let source = PersonalSyncHost::open_for(
            &source_identity,
            PersonalSyncHostConfig {
                graph,
                store_path: directory.path().join("source.redb"),
                roster: roster.clone(),
                selection: SyncSelection::default().with_blob_availability(true),
                peer_tickets: Vec::new(),
                peer_hints: Vec::new(),
                paired_nodes: Vec::new(),
                relay_urls: Vec::new(),
                bind: transport::BindIps::LOOPBACK,
                mdns: None,
            },
        )
        .await
        .unwrap();
        let destination = PersonalSyncHost::open_for(
            &destination_identity,
            PersonalSyncHostConfig {
                graph,
                store_path: directory.path().join("destination.redb"),
                roster,
                selection: SyncSelection::default().with_blob_availability(true),
                peer_tickets: vec![source.ticket().await.unwrap()],
                peer_hints: Vec::new(),
                paired_nodes: Vec::new(),
                relay_urls: Vec::new(),
                bind: transport::BindIps::LOOPBACK,
                mdns: None,
            },
        )
        .await
        .unwrap();
        source.pair_node(destination.node_id()).await.unwrap();

        let blob = source.stage_blob(container, payload.clone()).await.unwrap();

        // The destination learns the holder from the replicated observation,
        // never from the test. Give sync a moment to deliver it.
        let mut holders = Vec::new();
        for _ in 0..50 {
            holders = destination.blob_holders(blob).await.unwrap();
            if !holders.is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert_eq!(
            holders,
            vec![source.node_id()],
            "the availability record must name the source by a dialable node id"
        );

        let supplier = destination.fetch_blob_by_availability(blob).await.unwrap();
        assert_eq!(supplier, source.node_id());
        assert_eq!(
            destination
                .blobs()
                .get_bytes(BlobHash::from_bytes(blob))
                .await
                .unwrap(),
            payload,
            "the fetched bytes must be the staged bytes"
        );

        source
            .author(vec![PersonalGraphEvent::ObserveBlobAvailability {
                observation: incipit_session::personal_sync::BlobAvailabilityObservation {
                    record_id: Uuid::new_v4(),
                    container_id: container,
                    blob,
                    device: hex(&source.node_id()),
                    available: false,
                    at_ms: now_ms() + 1,
                },
            }])
            .await
            .unwrap();
        tokio::time::timeout(std::time::Duration::from_secs(10), async {
            while !destination.blob_holders(blob).await.unwrap().is_empty() {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        })
        .await
        .expect("a withdrawn copy must disappear from a sibling's fetch candidates");

        source.close().await.unwrap();
        destination.close().await.unwrap();
    }

    /// A fetched blob survives a store that collects untagged bytes: the
    /// destination collects every millisecond while it pulls a megabyte, and the
    /// bytes must still be there, leased, afterwards (long-runs D10).
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_fetched_blob_survives_a_collecting_store() {
        let directory = tempfile::tempdir().unwrap();
        let graph = [0x85; 32];
        let source_identity = InMemoryProvider::from_seed([0x86; 32]);
        let destination_identity = InMemoryProvider::from_seed([0x87; 32]);
        let roster = SyncRoster::new([
            source_identity.master_public_key().to_bytes(),
            destination_identity.master_public_key().to_bytes(),
        ]);
        let payload: Vec<u8> = (0..1usize << 20).map(|i| (i % 251) as u8).collect();
        let config = |name: &str, tickets| PersonalSyncHostConfig {
            graph,
            store_path: directory.path().join(name),
            roster: roster.clone(),
            selection: SyncSelection::default().with_blob_availability(true),
            peer_tickets: tickets,
            peer_hints: Vec::new(),
            paired_nodes: Vec::new(),
            relay_urls: Vec::new(),
            bind: transport::BindIps::LOOPBACK,
            mdns: None,
        };
        let source = PersonalSyncHost::open_for(&source_identity, config("source.redb", Vec::new()))
            .await
            .unwrap();
        let collecting = Arc::new(BlobStore::new_collecting(std::time::Duration::from_millis(
            1,
        )));
        let destination = PersonalSyncHost::open_for_with_blob_custody(
            &destination_identity,
            config("destination.redb", vec![source.ticket().await.unwrap()]),
            collecting.clone(),
            BlobReadAuthorizer::new(),
        )
        .await
        .unwrap();
        source.pair_node(destination.node_id()).await.unwrap();

        let blob = source
            .stage_blob(Uuid::from_u128(0x88), payload.clone())
            .await
            .unwrap();
        for _ in 0..50 {
            if !destination.blob_holders(blob).await.unwrap().is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        destination
            .fetch_blob_by_availability(blob)
            .await
            .expect("the fetch keeps its bytes through collection");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        assert_eq!(
            collecting
                .get_bytes(BlobHash::from_bytes(blob))
                .await
                .unwrap(),
            payload,
            "the leased bytes outlive later collection passes"
        );

        source.close().await.unwrap();
        destination.close().await.unwrap();
    }

    /// The filter has to hold on the product path, not only in the module that
    /// defines it. Three resident hosts on one roster, one offer: the addressee
    /// and the sender project it, the third device does not, and none of them
    /// were configured by hand to make that happen.
    #[tokio::test]
    async fn an_offer_over_live_sync_reaches_its_addressee_and_not_a_third_device() {
        let directory = tempfile::tempdir().unwrap();
        let graph = [0x91; 32];
        let identities = [
            InMemoryProvider::from_seed([0x92; 32]),
            InMemoryProvider::from_seed([0x93; 32]),
            InMemoryProvider::from_seed([0x94; 32]),
        ];
        let roster = SyncRoster::new(
            identities
                .iter()
                .map(|identity| identity.master_public_key().to_bytes()),
        );
        // Every device selects the offer facet. What differs is who they are.
        let selection = || SyncSelection::default().with_facets([TRANSFER_OFFER_FACET]);

        let mut hosts = Vec::new();
        for (index, identity) in identities.iter().enumerate() {
            let peer_tickets = match hosts.first() {
                Some(first) => vec![PersonalSyncHost::ticket(first).await.unwrap()],
                None => Vec::new(),
            };
            hosts.push(
                PersonalSyncHost::open_for(
                    identity,
                    PersonalSyncHostConfig {
                        graph,
                        store_path: directory.path().join(format!("device-{index}.redb")),
                        roster: roster.clone(),
                        selection: selection(),
                        peer_tickets,
                        peer_hints: Vec::new(),
                        paired_nodes: Vec::new(),
                        relay_urls: Vec::new(),
                        bind: transport::BindIps::LOOPBACK,
                        mdns: None,
                    },
                )
                .await
                .unwrap(),
            );
        }
        for node in [hosts[1].node_id(), hosts[2].node_id()] {
            hosts[0].pair_node(node).await.unwrap();
        }

        let offer = TransferOfferV1 {
            schema: TRANSFER_OFFER_FACET.to_string(),
            transfer_id: Uuid::from_u128(0x95),
            operation: pandect::transfer::TransferOperation::Copy,
            source: endpoint_for(&hosts[0]),
            destination: endpoint_for(&hosts[1]),
            pairing_id: "pairing-live".to_string(),
            manifest_blob: eidetic::Hash::of(b"manifest"),
            manifest_byte_len: 2048,
            nodes: 2,
            relations: 1,
            blobs: 1,
            blob_bytes: 44,
            offered_at_ms: now_ms(),
        };
        hosts[0]
            .author(incipit_session::transfer_offer::offer_events(&offer).unwrap())
            .await
            .unwrap();

        let mut addressed = Vec::new();
        for _ in 0..50 {
            addressed = hosts[1].offers().await.unwrap();
            if !addressed.is_empty() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        assert_eq!(addressed, vec![offer.clone()]);
        assert_eq!(
            hosts[0].offers().await.unwrap(),
            vec![offer],
            "a source sees what it sent"
        );
        assert!(
            hosts[2].offers().await.unwrap().is_empty(),
            "a third device on the same roster is not the addressee"
        );

        for host in hosts {
            host.close().await.unwrap();
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn private_sibling_topics_follow_live_pairing_and_unpairing() {
        let temp = tempfile::tempdir().unwrap();
        let identity = InMemoryProvider::from_seed([0x6b; 32]);
        let host = PersonalSyncHost::open_for(
            &identity,
            PersonalSyncHostConfig {
                graph: [0x6c; 32],
                store_path: temp.path().join("graph.redb"),
                roster: SyncRoster::new([identity.master_public_key().to_bytes()]),
                selection: SyncSelection::default(),
                peer_tickets: Vec::new(),
                peer_hints: Vec::new(),
                paired_nodes: Vec::new(),
                relay_urls: Vec::new(),
                bind: transport::BindIps::LOOPBACK,
                mdns: None,
            },
        )
        .await
        .unwrap();
        let peer = InMemoryProvider::from_seed([0x6d; 32])
            .master_public_key()
            .to_bytes();
        let topic = [0x6e; 32];
        host.register_sibling_topic(topic).await.unwrap();
        host.pair_node(peer).await.unwrap();
        assert_eq!(
            host.network.overlay().peers_for_topic(topic).await.unwrap()[0]
                .peer
                .to_bytes(),
            peer
        );
        assert_eq!(
            host.known_peers().await.unwrap().len(),
            1,
            "the graph overlay survives adding a sibling"
        );
        host.unpair_node(peer).await.unwrap();
        assert!(
            host.network
                .overlay()
                .peers_for_topic(topic)
                .await
                .unwrap()
                .is_empty()
        );
        assert!(host.known_peers().await.unwrap().is_empty());
        host.close().await.unwrap();
    }

    fn endpoint_for(host: &PersonalSyncHost) -> pandect::transfer::TransferEndpointV1 {
        pandect::transfer::TransferEndpointV1 {
            graph: format!("graphshell://graph/{}", hex(&host.graph())),
            persona: "personae://persona/owner".to_string(),
            device: format!("personae://device/{}", hex(&host.node_id())),
        }
    }

    /// The whole item, on the product path: two resident hosts, one turns
    /// encryption on, the other becomes able to read sealed operations without
    /// anything being handed between them outside the lane.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_paired_device_is_keyed_over_live_sync_and_reads_what_was_sealed() {
        let directory = tempfile::tempdir().unwrap();
        let graph = [0xc1; 32];
        let owner_identity = InMemoryProvider::from_seed([0xc2; 32]);
        let sibling_identity = InMemoryProvider::from_seed([0xc3; 32]);
        let roster = SyncRoster::new([
            owner_identity.master_public_key().to_bytes(),
            sibling_identity.master_public_key().to_bytes(),
        ]);
        let config = |name: &str| PersonalSyncHostConfig {
            graph,
            store_path: directory.path().join(format!("{name}.redb")),
            roster: roster.clone(),
            selection: SyncSelection::default(),
            peer_tickets: Vec::new(),
            peer_hints: Vec::new(),
            paired_nodes: Vec::new(),
            relay_urls: Vec::new(),
            bind: transport::BindIps::LOOPBACK,
            mdns: None,
        };

        let open_blobs = |dir: std::path::PathBuf| async move {
            crate::resident_blobs::ResidentBlobCustody::open(
                &dir,
                &crate::settings::ResidentContentSettings {
                    gc_interval_seconds: 1,
                    ..Default::default()
                },
            )
            .await
            .unwrap()
        };
        let owner_blobs = open_blobs(directory.path().join("owner-content")).await;
        let sibling_blobs = open_blobs(directory.path().join("sibling-content")).await;
        let owner = PersonalSyncHost::open_for_with_blob_custody(
            &owner_identity,
            config("owner"),
            owner_blobs.blobs(),
            owner_blobs.authorizer(),
        )
        .await
        .unwrap();
        let mut sibling_config = config("sibling");
        sibling_config.peer_tickets = vec![owner.ticket().await.unwrap()];
        let sibling = PersonalSyncHost::open_for_with_blob_custody(
            &sibling_identity,
            sibling_config,
            sibling_blobs.blobs(),
            sibling_blobs.authorizer(),
        )
        .await
        .unwrap();
        owner.pair_node(sibling.node_id()).await.unwrap();
        sibling.pair_node(owner.node_id()).await.unwrap();

        // Neither can read anything yet, which is the correct starting state.
        assert!(!owner.is_keyed().await);
        assert!(!sibling.is_keyed().await);

        owner.enable_encryption().await.unwrap();
        // Pairing is reachability; readership is named. The watch couples them
        // on the product path, and a test driving hosts directly says both.
        owner
            .admit_reader(sibling_identity.master_public_key().to_bytes(), "sibling")
            .await
            .unwrap();
        assert!(
            owner.is_keyed().await,
            "the creator reads from the moment it creates"
        );

        // The sibling's pre-key has to replicate before the owner can add it,
        // so this sweeps until the graph has carried it.
        let mut added = 0;
        for _ in 0..60 {
            added = owner.key_paired_devices().await.unwrap();
            if added > 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        assert_eq!(
            added, 1,
            "the owner keyed the paired device off the lane alone"
        );

        // And the sibling learns its epoch the same way, from the lane.
        let mut keyed = false;
        for _ in 0..60 {
            sibling.key_paired_devices().await.unwrap();
            keyed = sibling.is_keyed().await;
            if keyed {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        assert!(keyed, "the sibling became able to read sealed operations");

        let owner = Arc::new(owner);
        let sibling = Arc::new(sibling);
        super::super::domain_graph::tests::exercise_domains(
            directory.path(),
            owner.clone(),
            sibling.clone(),
            owner_blobs.clone(),
            sibling_blobs.clone(),
        )
        .await;
        // Now prove it means something: the owner seals a node, and the
        // sibling reads it. A sibling that had not been keyed would refuse
        // this operation rather than materialize it.
        let node = Uuid::from_u128(0xc4);
        owner
            .author(vec![PersonalGraphEvent::AddNode {
                id: node,
                address: "https://sealed-over-sync.test/".into(),
                title: "Sealed and read".into(),
            }])
            .await
            .unwrap();

        let mut arrived = false;
        for _ in 0..60 {
            let cards = sibling.supplemental_cards().await.unwrap();
            arrived = cards.iter().any(|card| card.source_id == node.to_string());
            if arrived {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        assert!(
            arrived,
            "a sealed node crossed and was read on the other side"
        );

        // A failed lane author must not strand the local session after it has
        // already prepared and persisted a removal. The member remains, and
        // the same revocation succeeds on the next attempt.
        let sibling_member = sibling.key_group.lock().await.member();
        owner
            .fail_next_key_author
            .store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(owner.revoke_device_keys(sibling_member).await.is_err());
        assert!(
            owner
                .key_group
                .lock()
                .await
                .has_member(sibling_member)
                .unwrap(),
            "failed lane authoring rolled the local removal back"
        );
        owner.revoke_device_keys(sibling_member).await.unwrap();
        assert!(
            !owner
                .key_group
                .lock()
                .await
                .has_member(sibling_member)
                .unwrap(),
            "the retry completed the same revocation"
        );

        Arc::try_unwrap(owner).ok().unwrap().close().await.unwrap();
        Arc::try_unwrap(sibling)
            .ok()
            .unwrap()
            .close()
            .await
            .unwrap();
        owner_blobs.shutdown().await.unwrap();
        sibling_blobs.shutdown().await.unwrap();
    }

    /// Creating the first epoch has the same failure boundary as add/remove:
    /// local sealed state must roll back when the lane never receives it.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn failed_group_creation_can_be_retried() {
        let directory = tempfile::tempdir().unwrap();
        let identity = InMemoryProvider::from_seed([0xc5; 32]);
        let host = PersonalSyncHost::open_for(
            &identity,
            PersonalSyncHostConfig {
                graph: [0xc6; 32],
                store_path: directory.path().join("retry.redb"),
                roster: SyncRoster::new([identity.master_public_key().to_bytes()]),
                selection: SyncSelection::default(),
                peer_tickets: Vec::new(),
                peer_hints: Vec::new(),
                paired_nodes: Vec::new(),
                relay_urls: Vec::new(),
                bind: transport::BindIps::LOOPBACK,
                mdns: None,
            },
        )
        .await
        .unwrap();

        host.fail_next_key_author
            .store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(host.enable_encryption().await.is_err());
        assert!(!host.is_keyed().await);
        assert!(!host.key_group_exists().await.unwrap());

        host.enable_encryption().await.unwrap();
        assert!(host.is_keyed().await);
        assert!(host.key_group_exists().await.unwrap());
        host.close().await.unwrap();
    }

    /// A device that can already see a key group must not start a second one.
    /// Two groups on one graph cannot read each other, and nothing on the lane
    /// would say which was meant.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_device_that_sees_a_key_group_does_not_start_another() {
        let directory = tempfile::tempdir().unwrap();
        let graph = [0xd1; 32];
        let owner_identity = InMemoryProvider::from_seed([0xd2; 32]);
        let sibling_identity = InMemoryProvider::from_seed([0xd3; 32]);
        let roster = SyncRoster::new([
            owner_identity.master_public_key().to_bytes(),
            sibling_identity.master_public_key().to_bytes(),
        ]);
        let config = |name: &str| PersonalSyncHostConfig {
            graph,
            store_path: directory.path().join(format!("{name}.redb")),
            roster: roster.clone(),
            selection: SyncSelection::default(),
            peer_tickets: Vec::new(),
            peer_hints: Vec::new(),
            paired_nodes: Vec::new(),
            relay_urls: Vec::new(),
            bind: transport::BindIps::LOOPBACK,
            mdns: None,
        };

        let owner = PersonalSyncHost::open_for(&owner_identity, config("owner"))
            .await
            .unwrap();
        let mut sibling_config = config("sibling");
        sibling_config.peer_tickets = vec![owner.ticket().await.unwrap()];
        let sibling = PersonalSyncHost::open_for(&sibling_identity, sibling_config)
            .await
            .unwrap();
        owner.pair_node(sibling.node_id()).await.unwrap();

        assert!(!owner.key_group_exists().await.unwrap());
        assert!(!sibling.key_group_exists().await.unwrap());

        owner.enable_encryption().await.unwrap();
        assert!(owner.key_group_exists().await.unwrap());

        // Once the create has replicated, the sibling can see it and knows to
        // wait rather than create.
        let mut sees = false;
        for _ in 0..60 {
            sees = sibling.key_group_exists().await.unwrap();
            if sees {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        assert!(sees, "the sibling can tell a group already exists");
        assert!(
            !sibling.is_keyed().await,
            "seeing a group is not being in it: it still waits to be added"
        );

        owner.close().await.unwrap();
        sibling.close().await.unwrap();
    }

    /// The order the happy-path receipt did not cover, and which it failed
    /// when finally asked: sealing happens first, and a device is keyed
    /// afterwards.
    ///
    /// It failed because admission read the writer attestation out of the
    /// record, and the record is inside the sealed body, so an unkeyed device
    /// could not tell an admitted writer from a stranger. It refused, and
    /// LogSync does not offer twice, so the operation was gone for good.
    ///
    /// The attestation and the observed frontier now travel in the signed
    /// header, where they are checkable without the payload key, so a sealed
    /// operation is held rather than refused and becomes readable the moment
    /// the key arrives, with nothing to re-fetch.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_device_keyed_after_sealed_writes_still_receives_them() {
        let directory = tempfile::tempdir().unwrap();
        let graph = [0xe1; 32];
        let owner_identity = InMemoryProvider::from_seed([0xe2; 32]);
        let sibling_identity = InMemoryProvider::from_seed([0xe3; 32]);
        let roster = SyncRoster::new([
            owner_identity.master_public_key().to_bytes(),
            sibling_identity.master_public_key().to_bytes(),
        ]);
        let config = |name: &str| PersonalSyncHostConfig {
            graph,
            store_path: directory.path().join(format!("{name}.redb")),
            roster: roster.clone(),
            selection: SyncSelection::default(),
            peer_tickets: Vec::new(),
            peer_hints: Vec::new(),
            paired_nodes: Vec::new(),
            relay_urls: Vec::new(),
            bind: transport::BindIps::LOOPBACK,
            mdns: None,
        };

        let owner = PersonalSyncHost::open_for(&owner_identity, config("owner"))
            .await
            .unwrap();
        let mut sibling_config = config("sibling");
        sibling_config.peer_tickets = vec![owner.ticket().await.unwrap()];
        let sibling = PersonalSyncHost::open_for(&sibling_identity, sibling_config)
            .await
            .unwrap();
        owner.pair_node(sibling.node_id()).await.unwrap();

        owner.enable_encryption().await.unwrap();
        owner
            .admit_reader(sibling_identity.master_public_key().to_bytes(), "sibling")
            .await
            .unwrap();

        // Sealed while the sibling is definitely not a member.
        let node = Uuid::from_u128(0xe4);
        owner
            .author(vec![PersonalGraphEvent::AddNode {
                id: node,
                address: "https://sealed-before-keying.test/".into(),
                title: "Sealed before the sibling could read".into(),
            }])
            .await
            .unwrap();
        assert!(!sibling.is_keyed().await);

        // Now key it, the ordinary way.
        for _ in 0..80 {
            if owner.key_paired_devices().await.unwrap() > 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        let mut keyed = false;
        for _ in 0..80 {
            sibling.key_paired_devices().await.unwrap();
            keyed = sibling.is_keyed().await;
            if keyed {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        assert!(keyed, "the sibling was keyed");

        // The question: does the operation it once refused ever arrive?
        let mut arrived = false;
        for _ in 0..80 {
            let cards = sibling.supplemental_cards().await.unwrap();
            arrived = cards.iter().any(|card| card.source_id == node.to_string());
            if arrived {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        assert!(
            arrived,
            "a device keyed after sealed writes must still receive them, or it              carries a permanent hole in the graph"
        );

        owner.close().await.unwrap();
        sibling.close().await.unwrap();
    }

    /// Three devices, the first count that exercises what two cannot:
    /// cross-author ordering of key steps, and whether a revocation performed
    /// on one device holds on the others.
    ///
    /// It used to fail. Membership was applied as commands while the condition
    /// behind it lived in each device's own settings, so the device that had
    /// not been told simply seated the departed device again. Now every device
    /// folds the same reader set off the lane and reconciles toward it, so the
    /// retirement is a fact all of them read rather than an instruction one of
    /// them was given.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_revocation_on_one_device_reaches_the_others() {
        let directory = tempfile::tempdir().unwrap();
        let graph = [0xf1; 32];
        let identities: Vec<InMemoryProvider> = (0xf2u8..0xf5)
            .map(|seed| InMemoryProvider::from_seed([seed; 32]))
            .collect();
        let roster = SyncRoster::new(
            identities
                .iter()
                .map(|identity| identity.master_public_key().to_bytes()),
        );

        let mut hosts: Vec<PersonalSyncHost> = Vec::new();
        for (index, identity) in identities.iter().enumerate() {
            let peer_tickets = match hosts.first() {
                Some(first) => vec![first.ticket().await.unwrap()],
                None => Vec::new(),
            };
            hosts.push(
                PersonalSyncHost::open_for(
                    identity,
                    PersonalSyncHostConfig {
                        graph,
                        store_path: directory.path().join(format!("device-{index}.redb")),
                        roster: roster.clone(),
                        selection: SyncSelection::default(),
                        peer_tickets,
                        peer_hints: Vec::new(),
                        paired_nodes: Vec::new(),
                        relay_urls: Vec::new(),
                        bind: transport::BindIps::LOOPBACK,
                        mdns: None,
                    },
                )
                .await
                .unwrap(),
            );
        }
        let siblings: Vec<[u8; 32]> = hosts.iter().skip(1).map(|host| host.node_id()).collect();
        for node in siblings {
            hosts[0].pair_node(node).await.unwrap();
        }

        hosts[0].enable_encryption().await.unwrap();

        // Readership is named, not inferred from having published a pre-key.
        // The pairing watch does this on pair; the test does it directly
        // because it drives the hosts rather than the watch.
        for identity in identities.iter().skip(1) {
            hosts[0]
                .admit_reader(identity.master_public_key().to_bytes(), "sibling")
                .await
                .unwrap();
        }

        // Key both siblings. Their pre-keys arrive from two authors, so this
        // is where interleaved per-author sequences would show if they broke
        // anything.
        let mut keyed_by_owner = 0;
        for _ in 0..120 {
            keyed_by_owner += hosts[0].key_paired_devices().await.unwrap();
            if keyed_by_owner >= 2 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        assert_eq!(keyed_by_owner, 2, "both siblings were keyed off the lane");

        for (index, host) in hosts.iter().enumerate().skip(1) {
            let mut keyed = false;
            for _ in 0..120 {
                host.key_paired_devices().await.unwrap();
                keyed = host.is_keyed().await;
                if keyed {
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
            assert!(
                keyed,
                "device {index} learned its epoch with three authors on the lane"
            );
        }

        // The owner revokes the third device. The claim under test is that the
        // second device learns of it from the lane, without the unpair ever
        // being typed on the second device.
        let departing = identities[2].master_public_key().to_bytes();
        hosts[0].retire_reader(departing).await.unwrap();

        let mut witness = None;
        for _ in 0..120 {
            hosts[1].key_paired_devices().await.unwrap();
            let members = hosts[1].key_group_members().await.unwrap();
            if members.len() == 2 {
                witness = Some(members);
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        }
        assert!(
            witness.is_some(),
            "a revocation performed on one device must reach the others through              the lane, or every device has to be told separately"
        );

        for host in hosts {
            host.close().await.unwrap();
        }
    }

    /// A rotted dial hint must cost the shortcut, never the host: the hint is
    /// what a previous run believed, and this run has no way to check it other
    /// than by trying.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_garbled_stored_dial_hint_does_not_stop_the_host_opening() {
        let directory = tempfile::tempdir().unwrap();
        let identity = InMemoryProvider::from_seed([0xa1; 32]);
        let host = PersonalSyncHost::open_for(
            &identity,
            PersonalSyncHostConfig {
                graph: [0xa2; 32],
                store_path: directory.path().join("hinted.redb"),
                roster: SyncRoster::new([identity.master_public_key().to_bytes()]),
                selection: SyncSelection::default(),
                peer_tickets: Vec::new(),
                peer_hints: vec!["not a ticket at all".into(), String::new()],
                paired_nodes: Vec::new(),
                relay_urls: Vec::new(),
                bind: transport::BindIps::LOOPBACK,
                mdns: None,
            },
        )
        .await
        .expect("a stored hint is best-effort; garbage must not stop the host");
        host.close().await.unwrap();
    }

    /// Reachability is not authority. A blob hash names bytes, not a right to
    /// them, so an unpaired peer is refused before any dial.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn fetching_from_an_unpaired_device_is_refused() {
        let directory = tempfile::tempdir().unwrap();
        let identity = InMemoryProvider::from_seed([0x91; 32]);
        let stranger = InMemoryProvider::from_seed([0x92; 32])
            .master_public_key()
            .to_bytes();
        let host = PersonalSyncHost::open_for(
            &identity,
            PersonalSyncHostConfig {
                graph: [0x93; 32],
                store_path: directory.path().join("lonely.redb"),
                roster: SyncRoster::new([identity.master_public_key().to_bytes()]),
                selection: SyncSelection::default().with_blob_availability(true),
                peer_tickets: Vec::new(),
                peer_hints: Vec::new(),
                paired_nodes: Vec::new(),
                relay_urls: Vec::new(),
                bind: transport::BindIps::LOOPBACK,
                mdns: None,
            },
        )
        .await
        .unwrap();

        // Bytes can already exist in the shared physical store under another scope.
        let unrelated = host
            .blobs()
            .put_bytes(b"another scope's bytes".to_vec())
            .await
            .unwrap();
        assert!(
            host.fetch_blob_by_availability(unrelated.to_bytes())
                .await
                .is_err()
        );
        assert!(
            host.fetch_blob(stranger, unrelated.to_bytes())
                .await
                .is_err()
        );
        assert!(
            !host
                .blob_authority
                .retaining_scopes(unrelated)
                .contains(&host.blob_scope)
        );
        let error = host
            .fetch_blob(stranger, [0x94; 32])
            .await
            .expect_err("an unpaired device must not be dialed");
        assert!(
            error.to_string().contains("not a paired device"),
            "the refusal must name the reason, got: {error}"
        );
        host.close().await.unwrap();
    }

    /// The counterpart to `smoke-transfer-accept.mjs`. That checks the bridge
    /// turns this form into the payload the host expects back; this checks the
    /// host emits the form at all.
    ///
    /// Both halves are needed because the failure is silent from either side:
    /// a card whose action carries no form renders no control, and an action
    /// whose form advertises no transfer submits a decision naming nothing.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_waiting_transfer_advertises_an_accept_form_naming_that_transfer() {
        let directory = tempfile::tempdir().unwrap();
        let identity = InMemoryProvider::from_seed([0xb1; 32]);
        let host = PersonalSyncHost::open_for(
            &identity,
            PersonalSyncHostConfig {
                graph: [0xb2; 32],
                store_path: directory.path().join("accept-form.redb"),
                roster: SyncRoster::new([identity.master_public_key().to_bytes()]),
                selection: SyncSelection::default().with_facets([TRANSFER_OFFER_FACET]),
                peer_tickets: Vec::new(),
                peer_hints: Vec::new(),
                paired_nodes: Vec::new(),
                relay_urls: Vec::new(),
                bind: transport::BindIps::LOOPBACK,
                mdns: None,
            },
        )
        .await
        .unwrap();

        let device = format!("personae://device/{}", hex(&host.node_id()));
        let offer = TransferOfferV1 {
            schema: TRANSFER_OFFER_FACET.to_string(),
            transfer_id: Uuid::from_u128(0xb3),
            operation: pandect::transfer::TransferOperation::Copy,
            source: pandect::transfer::TransferEndpointV1 {
                graph: "graphshell://graph/accept".to_string(),
                persona: "personae://persona/owner".to_string(),
                device: device.clone(),
            },
            destination: pandect::transfer::TransferEndpointV1 {
                graph: "graphshell://graph/accept".to_string(),
                persona: "personae://persona/owner".to_string(),
                device,
            },
            pairing_id: "pairing-accept".to_string(),
            manifest_blob: eidetic::Hash::of(b"manifest"),
            manifest_byte_len: 512,
            nodes: 2,
            relations: 1,
            blobs: 1,
            blob_bytes: 44,
            offered_at_ms: 1_700_000_000_000,
        };
        host.author(incipit_session::transfer_offer::offer_events(&offer).unwrap())
            .await
            .unwrap();

        let cards = host.supplemental_cards().await.unwrap();
        let accept = cards
            .iter()
            .flat_map(|card| card.actions.iter())
            .find(|action| action.intent == TRANSFER_ACCEPT_INTENT)
            .expect("a waiting transfer advertises accept");

        let form = accept
            .input_form
            .as_ref()
            .expect("the browser can only compose a payload it was given a form for");
        form.validate().expect("the advertised form is well formed");
        assert_eq!(form.schema, accept.schema);
        assert_eq!(form.fields.len(), 1);
        assert_eq!(form.fields[0].name, "transfer_id");
        assert_eq!(
            form.fields[0]
                .choices
                .iter()
                .map(|choice| choice.value.as_str())
                .collect::<Vec<_>>(),
            [offer.transfer_id.to_string().as_str()],
            "the only accept-able transfer is the one this card is about"
        );

        // Every other card stays read-only. Opening the action door for one
        // card must not open it for the projection at large.
        assert!(
            cards
                .iter()
                .filter(|card| card.source_id != offer.transfer_id.to_string())
                .all(|card| card.actions.is_empty())
        );

        host.close().await.unwrap();
    }
}
