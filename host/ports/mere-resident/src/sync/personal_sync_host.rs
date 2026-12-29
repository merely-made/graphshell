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
/// The largest synced message, both ways. One edit of a shared domain travels in
/// one message, and an application may save well over the 256 KB of the default.
const SYNC_FRAME_BYTES: u32 = 4 * 1024 * 1024;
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
    pub peer_hints: Vec<String>,
    pub paired_nodes: Vec<[u8; 32]>,
    pub relay_urls: Vec<RelayUrl>,
    pub bind: BindIps,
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

enum TransportKey {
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

#[derive(Clone, Copy)]
enum Seat<'a> {
    Listed(&'a ListedDevice),
    #[cfg(test)]
    Attested(&'a Arc<dyn IdentityProvider>),
}

pub struct PersonalSyncHost {
    graph: [u8; 32],
    store_path: PathBuf,
    replica: Arc<Mutex<PersonalGraphReplica<RedbBackend>>>,
    joined: JoinedSpace<PersonalGraphExt>,
    network: OverlayHost,
    blobs: Arc<BlobStore>,
    owns_blob_store: bool,
    blob_authority: BlobReadAuthorizer,
    blob_scope: BlobScope,
    own_root: [u8; 32],
    key_group: Mutex<GraphKeyGroup>,
    keys: Arc<RwLock<Option<Arc<DataKeyring>>>>,
    seals: super::personal_seals::PersonalGraphSeals,
    sibling_topics: Mutex<Vec<[u8; 32]>>,
    door: super::personal_door::PersonalGraphDoor,
    listed: Option<ListedDevice>,
    listed_writer: Option<stickleback::Writer>,
    retiring: Mutex<Option<GraphKeyGroup>>,
    #[cfg(test)]
    fail_next_key_author: std::sync::atomic::AtomicBool,
}

impl PersonalSyncHost {
    pub async fn open_listed<P: IdentityProvider + ?Sized>(
        identity: &P,
        device: &ListedDevice,
        config: PersonalSyncHostConfig,
    ) -> Result<Self, PersonalSyncHostError> {
        Self::open_owning(identity, Seat::Listed(device), config, None).await
    }

    #[cfg(test)]
    pub(crate) async fn open_listed_lan_for_test<P: IdentityProvider + ?Sized>(
        identity: &P,
        device: &ListedDevice,
        config: PersonalSyncHostConfig,
        shared: Option<(Arc<BlobStore>, BlobReadAuthorizer)>,
    ) -> Result<Self, PersonalSyncHostError> {
        let ip = config.bind.v4;
        assert!(ip.is_private() && config.relay_urls.is_empty() && config.mdns.is_none());
        let (seat, lan) = (Seat::Listed(device), Some(ip.into()));
        match shared {
            Some((blobs, reads)) => Self::open_as(identity, seat, config, blobs, reads, lan).await,
            None => Self::open_owning(identity, seat, config, lan).await,
        }
    }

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
        let opened = async {
            let authority = BlobReadAuthorizer::new();
            let scope = BlobScope::new(config.graph);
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

    pub async fn open_listed_with_blob_custody<P: IdentityProvider + ?Sized>(
        identity: &P,
        device: &ListedDevice,
        config: PersonalSyncHostConfig,
        blobs: Arc<BlobStore>,
        blob_authority: BlobReadAuthorizer,
    ) -> Result<Self, PersonalSyncHostError> {
        Self::open_as(identity, Seat::Listed(device), config, blobs, blob_authority, None).await
    }

    async fn open_as<P: IdentityProvider + ?Sized>(
        identity: &P,
        seat: Seat<'_>,
        config: PersonalSyncHostConfig,
        blobs: Arc<BlobStore>,
        blob_authority: BlobReadAuthorizer,
        lan_only: Option<std::net::IpAddr>,
    ) -> Result<Self, PersonalSyncHostError> {
        let listed = match seat {
            Seat::Listed(device) => Some(device.clone()),
            #[cfg(test)]
            Seat::Attested(_) => None,
        };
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
        let device = hex(&transport_public);
        let selection = config
            .selection
            .with_local_device(&device)
            .with_synthetic_addresses([transfer_offer_rule()]);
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
                replica
                    .present(presented.persona.clone(), presented.device.clone())
                    .await?;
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
        let caught_up =
            incipit_session::personal_sync::key_agreement(&replica.sync_store(), config.graph)
                .await
                .map_err(PersonalSyncHostError::Graph)?;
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
            IrohOverlay::builder()
                .gossip()
                .sync_limits(murm_sync::StreamSyncOverrides {
                    max_frame_bytes: Some(SYNC_FRAME_BYTES),
                    ..Default::default()
                }),
            overlay,
            &HostPolicy {
                mdns: config.mdns.clone(),
                relay_urls: config.relay_urls.clone(),
                bind: config.bind,
            },
        )
        .await
        .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))?;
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
        let door = super::personal_door::PersonalGraphDoor::open(offer, config.roster.clone());
        let joined = JoinedSpace::join_gated::<_, u64, _, _, _>(
            &endpoint,
            &gossip,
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
                lists: Default::default(),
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
            listed,
            listed_writer: writer,
            retiring: Mutex::new(retiring),
            #[cfg(test)]
            fail_next_key_author: std::sync::atomic::AtomicBool::new(false),
        };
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
        if let Err(reason) = host.take_first_permit().await {
            tracing::debug!(%reason, "no first permission here yet");
        }
        Ok(host)
    }

    pub fn graph(&self) -> [u8; 32] {
        self.graph
    }

    pub(crate) fn stage_transport(&self) -> &IrohTransport {
        self.network.carrier()
    }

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

    pub fn follow(&self, follower: impl Fn() -> bool + Send + Sync + 'static) {
        self.door.follow(follower);
    }

    pub fn roster_changes(&self) -> tokio::sync::watch::Receiver<SyncRoster> {
        self.door.roster_changes()
    }

    pub fn space_parts(&self) -> Option<(murm_sync::SpaceHost, murm_sync::GossipPeers)> {
        self.network.overlay().space_parts()
    }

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

    pub fn seals(&self) -> super::personal_seals::PersonalGraphSeals {
        self.seals.clone()
    }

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

    pub fn blobs(&self) -> &BlobStore {
        &self.blobs
    }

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

    async fn is_paired(&self, peer: &PeerID) -> bool {
        match self.known_peers().await {
            Ok(peers) => peers.iter().any(|known| &known.peer == peer),
            Err(error) => {
                tracing::warn!(%error, "could not list paired devices; refusing the fetch");
                false
            },
        }
    }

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

    pub async fn set_roster(&self, roster: SyncRoster) {
        let mut replica = self.replica.lock().await;
        replica.set_roster(roster.clone());
        if self.door.set_roster(roster) {
            self.joined.rejudge();
        }
    }

    pub fn sync_status(&self) -> SyncStatus {
        self.joined.sync_status()
    }

    pub fn node_id(&self) -> [u8; 32] {
        self.network.local_peer_id().to_bytes()
    }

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

    pub fn is_own_device(&self, node_id: &[u8; 32]) -> bool {
        self.blob_authority.readers(self.blob_scope).contains(node_id)
    }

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

    pub async fn peer_ticket(
        &self,
        node: [u8; 32],
    ) -> Result<Option<String>, PersonalSyncHostError> {
        self.network
            .peer_ticket(node)
            .await
            .map_err(|error| PersonalSyncHostError::Transport(error.to_string()))
    }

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

    pub async fn serves_blobs(&self) -> bool {
        self.replica.lock().await.serves_blob_availability()
    }

    pub fn is_listed(&self) -> bool {
        self.listed_writer.is_some()
    }

    pub(super) fn listed(&self) -> Option<&ListedDevice> {
        self.listed.as_ref()
    }

    pub fn listed_writer(&self) -> Option<&stickleback::Writer> {
        self.listed_writer.as_ref()
    }

    pub async fn is_keyed(&self) -> bool {
        self.key_group.lock().await.is_keyed()
    }

    /// Whether this graph has been given a device's prekey, by any device.
    pub async fn holds_prekey(&self, bundle: &[u8]) -> Result<bool, PersonalSyncHostError> {
        use incipit_session::personal_sync::{KeyAgreementEvent, key_agreement};
        let store = self.replica.lock().await.sync_store();
        let steps = key_agreement(&store, self.graph).await?;
        let held = |step: &KeyAgreementEvent| matches!(step, KeyAgreementEvent::Prekey(held) if held == bundle);
        Ok(steps.iter().any(|step| held(&step.step)))
    }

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

    pub async fn key_group_members(
        &self,
    ) -> Result<Vec<stickleback::GroupRecipientId>, PersonalSyncHostError> {
        self.key_group.lock().await.members().map_err(key_error)
    }

    pub async fn enable_encryption(&self) -> Result<(), PersonalSyncHostError> {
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

    pub async fn key_paired_devices(&self) -> Result<usize, PersonalSyncHostError> {
        self.seat_from_retiring().await?;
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

        if !keyed {
            return Ok(0);
        }

        let readers = {
            let replica = self.replica.lock().await;
            replica.projection_with(&IncipitFold).await?.readers
        };
        let seated = self.key_group_members().await?;
        let mine = self.key_group.lock().await.member();
        let prekeys = Seats::read(self.graph, &steps, &writers);

        let mut changes = 0;
        for &member in &seated {
            if member == mine {
                continue;
            }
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

    pub async fn retire_reader(&self, root: [u8; 32]) -> Result<(), PersonalSyncHostError> {
        self.author(vec![PersonalGraphEvent::RetireReader { root }])
            .await
    }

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

    pub(super) async fn refresh_keyring(&self) -> Result<(), PersonalSyncHostError> {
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
        let changed = state.keys.as_ref().map(|keys| keys.epoch_ids())
            != keyring.as_ref().map(|keys| keys.epoch_ids());
        state.keys = keyring;
        let can_write = state.keys.is_some() && members.contains(&mine);
        let relisted = !state.writers.device_texts().eq(writers.device_texts());
        let learnt = relisted
            || !state.writers.persona_texts().eq(writers.persona_texts())
            || state.writers.permits() != writers.permits();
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
        if learnt {
            state.lists.send_replace(());
        }
        Ok(())
    }

    pub(super) async fn reading_mail(&self) -> Result<Vec<incipit_session::personal_sync::ReadingMessage>, String> {
        let replica = self.replica.lock().await;
        Ok(replica.projection_with(&IncipitFold).await.map_err(|e| e.to_string())?.reading_messages)
    }

    /// Publish the current service keys before the request that needs them.
    pub(super) async fn present_reader(&self, persona: String, device: String) -> Result<(), String> {
        let op = self.replica.lock().await.present(persona, device).await.map_err(|e| e.to_string())?;
        if let Some(op) = op {
            self.joined.publish(op).map_err(|e| e.to_string())?;
        }
        self.refresh_keyring().await.map_err(|e| e.to_string())
    }

    /// Each sealed copy of a shared key that a listed machine put in this graph.
    pub(super) async fn shared_key_copies(&self) -> Result<Vec<Vec<u8>>, PersonalSyncHostError> {
        let replica = self.replica.lock().await;
        Ok(replica.projection_with(&IncipitFold).await?.shared_keys)
    }

    pub async fn offers(&self) -> Result<Vec<TransferOfferV1>, PersonalSyncHostError> {
        let projection = self
            .replica
            .lock()
            .await
            .projection_with(&IncipitFold)
            .await?;
        Ok(offers_in(&projection))
    }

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
                actions: offers
                    .iter()
                    .find(|offer| offer.transfer_id == node.id)
                    .map(|offer| {
                        vec![IdentityProjectionAction {
                            intent: TRANSFER_ACCEPT_INTENT,
                            schema: TRANSFER_ACCEPT_SCHEMA,
                            label: "Accept transfer",
                            payload: None,
                            native_only: true,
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

async fn accept_incoming(
    replica: &Mutex<PersonalGraphReplica<RedbBackend>>,
    keys: &RwLock<Option<Arc<DataKeyring>>>,
    graph: [u8; 32],
    operation: &p2panda_core::Operation<PersonalGraphExt>,
) -> Result<bool, stickleback::ProcessError> {
    let replica = replica.lock().await;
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
        let owner_vault = super::super::listed_device::tests::lockable_custody_for(
            &config("owner").store_path.with_extension("custody"),
            &owner_identity,
        );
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

        assert!(!owner.is_keyed().await);
        assert!(!sibling.is_keyed().await);

        owner.enable_encryption().await.unwrap();
        owner
            .admit_reader(sibling_identity.master_public_key().to_bytes(), "sibling")
            .await
            .unwrap();
        assert!(
            owner.is_keyed().await,
            "the creator reads from the moment it creates"
        );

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
            owner_vault,
        )
        .await;
        super::super::domain_graph::tests::projects::exercise_projects(
            directory.path(),
            [owner.clone(), sibling.clone()],
            [owner_blobs.clone(), sibling_blobs.clone()],
        )
        .await;
        super::super::domain_graph::tests::lines::carry::exercise_carry(
            directory.path(),
            [owner.clone(), sibling.clone()],
            [owner_blobs.clone(), sibling_blobs.clone()],
        )
        .await;
        super::super::domain_graph::tests::lines::exercise_lines(
            directory.path(),
            [owner.clone(), sibling.clone()],
            [owner_blobs.clone(), sibling_blobs.clone()],
        )
        .await;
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

        for identity in identities.iter().skip(1) {
            hosts[0]
                .admit_reader(identity.master_public_key().to_bytes(), "sibling")
                .await
                .unwrap();
        }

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

        assert!(
            cards
                .iter()
                .filter(|card| card.source_id != offer.transfer_id.to_string())
                .all(|card| card.actions.is_empty())
        );

        host.close().await.unwrap();
    }
}
