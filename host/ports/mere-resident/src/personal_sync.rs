use std::path::{Path, PathBuf};
use std::sync::Arc;

use personae::{IdentityProvider, ProfileId};

use crate::door::device_broker::{DeviceSurface, DeviceSurfaceHandle};
use crate::door::identity_endpoint::TransferDecision;
use crate::resident_blobs::{LEGACY_PERSONAL_LEASE, LegacyBlobMigration, ResidentBlobCustody};
use crate::resident_devices::DeviceDirectorySource;
use crate::settings::{
    self as owner_settings, OwnerSettings, OwnerSettingsError, SyncOverrides,
};
use crate::sync::personal_sync_host::{
    PersonalSyncHost, PersonalSyncHostConfig, PersonalSyncHostError,
};
use crate::sync::transfer_staging::{receive_transfer, released_blobs_for};
use incipit_session::personal_sync::{PersonalGraphEvent, SyncRoster, SyncSelection};

const PERSONAL_GRAPH_DOMAIN: &[u8] = b"mere.graphshell/personal-graph/v1";

const PAIRING_POLL: std::time::Duration = std::time::Duration::from_secs(5);

pub fn personal_graph_id(name: &str) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(PERSONAL_GRAPH_DOMAIN);
    hasher.update(name.as_bytes());
    *hasher.finalize().as_bytes()
}

#[derive(Debug, thiserror::Error)]
pub enum DeviceSyncError {
    #[error(transparent)]
    Settings(#[from] OwnerSettingsError),
    #[error(transparent)]
    Host(#[from] PersonalSyncHostError),
    #[error(transparent)]
    Listed(#[from] crate::sync::listed_device::ListedError),
    #[error(
        "no personal graph is configured for profile {profile:?}; set sync.graph in {path} first"
    )]
    NoGraphConfigured { profile: String, path: String },
}

impl DeviceSyncError {
    pub fn listed_refusal(&self) -> Option<&crate::sync::listed_device::ListedError> {
        match self {
            Self::Listed(error) | Self::Host(PersonalSyncHostError::Listed(error)) => Some(error),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeedNote {
    pub address: String,
    pub title: String,
}

const BLOB_FETCH_WAIT_TICK: std::time::Duration = std::time::Duration::from_secs(2);
const BLOB_FETCH_WAIT_TICKS: u64 = 30;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlobAction {
    Stage { path: PathBuf },
    Fetch { blob: [u8; 32] },
}

pub fn resolve_data_root(
    app_dir: &Path,
    vault_dir: &Path,
    override_path: Option<PathBuf>,
) -> Result<PathBuf, DeviceSyncError> {
    if let Some(explicit) = override_path {
        return Ok(explicit);
    }
    owner_settings::refuse_old_data_root(vault_dir)?;
    Ok(owner_settings::default_data_root(app_dir))
}

pub struct PersonalSyncStarted {
    pub host: Arc<PersonalSyncHost>,
    pub surface: DeviceSurfaceHandle,
    pub directory: DeviceDirectorySource,
    pub node_id: String,
    pub ticket: String,
}

pub async fn start<P: IdentityProvider + ?Sized>(
    identity: &P,
    listed: crate::sync::listed_device::ListedCustody,
    app_dir: &Path,
    vault_dir: &Path,
    profile: &ProfileId,
    data_root_override: Option<PathBuf>,
    overrides: SyncOverrides,
    peer_tickets: Vec<String>,
    seed_notes: Vec<SeedNote>,
    blob_actions: Vec<BlobAction>,
    blob_custody: ResidentBlobCustody,
) -> Result<Option<PersonalSyncStarted>, DeviceSyncError> {
    let settings_file = owner_settings::settings_path(app_dir, profile);
    let stored = OwnerSettings::load(&settings_file)?;
    tracing::info!(
        path = %settings_file.display(),
        configured = stored.sync.is_some(),
        "owner settings"
    );
    let Some(sync) = owner_settings::resolve_sync(stored.sync, overrides) else {
        return Ok(None);
    };

    let graph = personal_graph_id(&sync.graph);
    let data_root = resolve_data_root(app_dir, vault_dir, data_root_override)?;
    let store_path = sync.store_path.clone().unwrap_or_else(|| {
        data_root
            .join("personal-sync")
            .join(format!("{}.redb", owner_settings::hex32(&graph)))
    });
    let device = listed.open(graph)?;
    tracing::info!("personal graph opens listed");
    let blob_scope = transport::BlobScope::new(graph);
    blob_custody
        .reserve_scope(blob_scope)
        .map_err(|error| DeviceSyncError::Host(PersonalSyncHostError::Transport(error)))?;
    let legacy_blob_root = store_path.with_extension("blobs");
    match blob_custody
        .migrate_legacy_store(&legacy_blob_root, blob_scope, LEGACY_PERSONAL_LEASE)
        .await
        .map_err(|error| DeviceSyncError::Host(PersonalSyncHostError::Transport(error)))?
    {
        LegacyBlobMigration::Copied { blobs } => tracing::info!(
            source = %legacy_blob_root.display(),
            blobs,
            "imported the personal graph's old blob store into resident custody"
        ),
        LegacyBlobMigration::AlreadyComplete { blobs } => tracing::debug!(
            source = %legacy_blob_root.display(),
            blobs,
            "personal graph blob migration remains verified"
        ),
        LegacyBlobMigration::SourceAbsent | LegacyBlobMigration::AlreadyShared => {},
    }
    blob_custody
        .bind_scope(blob_scope)
        .await
        .map_err(|error| PersonalSyncHostError::Transport(error))?;
    let mut roots = sync.roster_root_keys()?;
    roots.push(identity.persona_public_key().to_bytes());
    roots.sort_unstable();
    roots.dedup();
    let paired_devices = paired_nodes_with_roots(&sync)?;
    let paired_nodes = paired_devices.keys().copied().collect::<Vec<_>>();
    let relays = murm_sync::overlay::HostPolicy::parse_relay_urls(
        sync.relay_urls.iter().map(String::as_str),
    )
    .map_err(|error| DeviceSyncError::Host(PersonalSyncHostError::Transport(error.to_string())))?;
    if !relays.is_empty() {
        tracing::info!(relays = relays.len(), "personal sync will register relays");
    }
    let mut facets = sync.lanes.facets.clone();
    for facet in crate::sync::receipts::sync_facets() {
        if !facets.iter().any(|selected| selected == facet) {
            facets.push(facet.to_string());
        }
    }
    let selection = SyncSelection::default()
        .with_facets(facets)
        .with_access_records(sync.lanes.access_records)
        .with_saved_scenes(sync.lanes.saved_scenes)
        .with_handler_preferences(sync.lanes.handler_preferences)
        .with_blob_availability(sync.lanes.blob_availability)
        .with_synthetic_addresses([crate::sync::receipts::sync_address_rule()]);

    let peer_hints: Vec<String> = sync
        .paired_devices
        .iter()
        .filter_map(|device| device.last_endpoint.clone())
        .collect();
    if !peer_hints.is_empty() {
        tracing::info!(hints = peer_hints.len(), "seeding stored dial hints");
    }
    let sole_creator = sync.encrypted && peer_tickets.is_empty()
        && paired_nodes.is_empty() && roots.len() == 1;
    let config = PersonalSyncHostConfig {
        graph,
        store_path,
        roster: SyncRoster::new(roots),
        selection,
        peer_tickets,
        peer_hints,
        paired_nodes: paired_nodes.clone(),
        relay_urls: relays,
        bind: transport::BindIps::WILDCARD,
        mdns: Some(murm_sync::overlay::MdnsDiscoveryMode::Active),
    };
    let (blobs, authorizer) = (blob_custody.blobs(), blob_custody.authorizer());
    let host = Arc::new(
        PersonalSyncHost::open_listed_with_blob_custody(
            identity, &device, config, blobs, authorizer,
        )
        .await?,
    );
    if sole_creator {
        ensure_encryption(&host, &sync).await;
    }
    let node_id = owner_settings::hex32(&host.node_id());
    let ticket = host.ticket().await?;
    tracing::info!(
        graph = %owner_settings::hex32(&graph),
        node_id = %node_id,
        paired = sync.paired_devices.len(),
        ticket = %ticket,
        "personal graph sync listening"
    );
    for device in sync.receive_only_devices() {
        tracing::warn!(
            node = %device.node_id,
            label = %device.label,
            "paired device has no roster root: it will receive this graph, and \
             its own writes will be refused"
        );
    }

    for note in seed_notes {
        host.author(vec![PersonalGraphEvent::AddNode {
            id: uuid::Uuid::new_v4(),
            address: note.address.clone(),
            title: note.title.clone(),
        }])
        .await?;
        tracing::info!(address = %note.address, title = %note.title, "authored a node");
    }

    run_blob_actions(&host, blob_actions).await;

    let clip_shelf = Arc::new(crate::resident_holder::PairedShelf::new(
        Arc::clone(&host),
        settings_file.clone(),
    ));
    let directory = DeviceDirectorySource::live(Arc::clone(&host), settings_file.clone());
    let introduced = introduced(&host, &sync, paired_devices).await;
    spawn_pairing_watch(
        Arc::clone(&host),
        settings_file,
        introduced,
        identity.persona_public_key().to_bytes(),
    );
    let reader_host = Arc::clone(&host);
    let blob_reader: Arc<crate::door::device_broker::BlobReader> =
        Arc::new(move |resource: &chirograph::ContentHash| {
            let host = Arc::clone(&reader_host);
            let hash = transport::BlobHash::from_bytes(resource.0);
            tokio::task::block_in_place(|| {
                tokio::runtime::Handle::current()
                    .block_on(async { host.blobs().get_bytes(hash).await })
                    .ok()
                    .map(|bytes| bytes.to_vec())
            })
        });
    let surface: DeviceSurfaceHandle = Arc::new(tokio::sync::RwLock::new(DeviceSurface {
        cards: host.supplemental_cards().await?,
        released_blobs: Vec::new(),
        decisions: Default::default(),
        blob_reader: Some(blob_reader),
        clip_shelf: Some(clip_shelf),
    }));
    spawn_card_refresh(Arc::clone(&host), Arc::clone(&surface));
    spawn_receipt_intake(
        Arc::clone(&host),
        crate::sync::receipts::inbox_dir(&data_root),
    );
    spawn_accept_watch(host.clone(), Arc::clone(&surface));
    Ok(Some(PersonalSyncStarted {
        host,
        surface,
        directory,
        node_id,
        ticket,
    }))
}

async fn run_blob_actions(host: &PersonalSyncHost, actions: Vec<BlobAction>) {
    for action in actions {
        match action {
            BlobAction::Stage { path } => stage_blob(host, &path).await,
            BlobAction::Fetch { blob } => fetch_blob(host, blob).await,
        }
    }
}

async fn stage_blob(host: &PersonalSyncHost, path: &Path) {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            tracing::error!(path = %path.display(), %error, "could not read the file to stage");
            return;
        },
    };
    let byte_len = bytes.len();
    let container = uuid::Uuid::new_v4();
    match host.stage_blob(container, bytes).await {
        Ok(blob) => tracing::info!(
            path = %path.display(),
            byte_len,
            container = %container,
            blob = %owner_settings::hex32(&blob),
            "staged a blob; a paired device can now fetch it by this hash"
        ),
        Err(error) => {
            tracing::error!(path = %path.display(), %error, "could not stage the blob")
        },
    }
}

async fn fetch_blob(host: &PersonalSyncHost, blob: [u8; 32]) {
    let mut holders = Vec::new();
    for _ in 0..BLOB_FETCH_WAIT_TICKS {
        holders = host.blob_holders(blob).await.unwrap_or_default();
        if !holders.is_empty() {
            break;
        }
        tokio::time::sleep(BLOB_FETCH_WAIT_TICK).await;
    }
    if holders.is_empty() {
        report_unadvertised_blob(host, blob).await;
        return;
    }
    match host.fetch_blob_by_availability(blob).await {
        Ok(supplier) => tracing::info!(
            blob = %owner_settings::hex32(&blob),
            supplier = %owner_settings::hex32(&supplier),
            "fetched a blob from a paired device"
        ),
        Err(error) => tracing::error!(
            blob = %owner_settings::hex32(&blob),
            %error,
            "could not fetch the blob"
        ),
    }
}

async fn report_unadvertised_blob(host: &PersonalSyncHost, blob: [u8; 32]) {
    let peers = host.known_peers().await.unwrap_or_default();
    let addressed = peers.iter().filter(|peer| peer.reachable).count();
    let connected = peers.iter().filter(|peer| peer.connected).count();
    let waited_s = BLOB_FETCH_WAIT_TICKS * BLOB_FETCH_WAIT_TICK.as_secs();
    let blob = owner_settings::hex32(&blob);
    if peers.is_empty() {
        tracing::error!(
            %blob,
            waited_s,
            "no device is paired onto this graph's overlay, so \
             nothing could advertise this blob"
        );
        return;
    }
    match silence(peers.len(), addressed, connected) {
        Some(Silence::Unfound) => tracing::error!(
            %blob,
            waited_s,
            peers = peers.len(),
            "no paired device has an address, so no advertisement \
             could arrive: local discovery has not found one on this \
             network, and no saved hint or relay names one. Check \
             that the holder is on, and on this network"
        ),
        Some(Silence::Unanswered) => tracing::error!(
            %blob,
            waited_s,
            peers = peers.len(),
            "no paired device has a live path, so no \
             advertisement could arrive. This is a connectivity \
             failure, not a missing blob: check a firewall on \
             either end, then whether a relay is configured and \
             reachable"
        ),
        None => tracing::error!(
            %blob,
            waited_s,
            peers = peers.len(),
            connected,
            "a device is connected but none advertised this \
             blob. The holder most likely never staged it, or \
             staged it with the blob-availability lane disabled"
        ),
    }
}

type PairedNodes = std::collections::BTreeMap<[u8; 32], Option<[u8; 32]>>;

fn paired_nodes_with_roots(
    sync: &owner_settings::SyncSettings,
) -> Result<PairedNodes, OwnerSettingsError> {
    let mut paired = std::collections::BTreeMap::new();
    for device in &sync.paired_devices {
        let node = owner_settings::parse_hex32(&device.node_id)?;
        let root = match device.root.as_deref() {
            Some(root) => Some(owner_settings::parse_hex32(root)?),
            None => None,
        };
        paired.insert(node, root);
    }
    Ok(paired)
}

/// Leaves out the devices paired while nothing was running to introduce them:
/// the graph has never held their prekey, so the watch takes them as arrivals.
/// One that was introduced and later retired stays retired.
async fn introduced(
    host: &PersonalSyncHost,
    sync: &owner_settings::SyncSettings,
    mut paired: PairedNodes,
) -> PairedNodes {
    for device in &sync.paired_devices {
        let Ok(node) = owner_settings::parse_hex32(&device.node_id) else {
            continue;
        };
        let prekey = device.prekey.as_deref().map(owner_settings::parse_hex);
        let Some(Ok(prekey)) = prekey else { continue };
        match host.holds_prekey(&prekey).await {
            Ok(true) => {},
            Ok(false) => drop(paired.remove(&node)),
            Err(error) => tracing::warn!(
                %error,
                node = %device.node_id,
                "could not tell whether a paired device was introduced to this graph"
            ),
        }
    }
    paired
}

fn spawn_pairing_watch(
    host: Arc<PersonalSyncHost>,
    settings_file: PathBuf,
    already_applied: PairedNodes,
    local_root: [u8; 32],
) {
    let mut applied = already_applied;
    let mut reported: Option<Vec<(String, bool, bool)>> = None;
    armillary::tasks::spawn_tracked(async move {
        loop {
            tokio::time::sleep(PAIRING_POLL).await;
            let reloaded = match OwnerSettings::load(&settings_file) {
                Ok(settings) => settings,
                Err(error) => {
                    tracing::warn!(%error, "could not reload owner settings");
                    continue;
                },
            };
            let Some(sync) = reloaded.sync else { continue };
            let desired: PairedNodes = match paired_nodes_with_roots(&sync) {
                Ok(paired) => paired,
                Err(error) => {
                    tracing::warn!(%error, "owner settings hold an unusable node id");
                    continue;
                },
            };

            reconcile_roster(&host, &sync, local_root).await;
            reconcile_authority(&host, &desired, &mut applied).await;
            apply_arrivals(&host, &sync, &desired, &mut applied).await;
            apply_departures(&host, &desired, &mut applied).await;
            ensure_encryption(&host, &sync).await;
            key_paired_devices(&host).await;
            give_permits(&host, &sync).await;
            refresh_peer_directory(&host, &settings_file, &sync, &mut reported).await;
        }
    });
}

async fn reconcile_roster(
    host: &PersonalSyncHost,
    sync: &owner_settings::SyncSettings,
    local_root: [u8; 32],
) {
    match sync.roster_root_keys() {
        Ok(mut roots) => {
            roots.push(local_root);
            roots.sort_unstable();
            roots.dedup();
            let roots_len = roots.len();
            let next = SyncRoster::new(roots);
            if host.roster().await != next {
                host.set_roster(next).await;
                tracing::info!(admitted = roots_len, "personal sync roster changed");
            }
        },
        Err(error) => tracing::warn!(%error, "owner settings hold an unusable roster root"),
    }
}

async fn reconcile_authority(
    host: &PersonalSyncHost,
    desired: &PairedNodes,
    applied: &mut PairedNodes,
) {
    let authority_changes: Vec<([u8; 32], Option<[u8; 32]>, Option<[u8; 32]>)> = desired
        .iter()
        .filter_map(|(node, next)| {
            let previous = applied.get(node)?;
            (previous != next).then_some((*node, *previous, *next))
        })
        .collect();
    for (node, previous, next) in authority_changes {
        if let Some(root) = previous {
            match host.retire_reader(root).await {
                Ok(()) => tracing::info!(
                    node = %owner_settings::hex32(&node),
                    "retired the device's previous readership"
                ),
                Err(error) => {
                    tracing::warn!(
                        %error,
                        node = %owner_settings::hex32(&node),
                        "could not revoke changed key authority; will retry"
                    );
                    continue;
                },
            }
        }
        applied.insert(node, next);
    }
}

async fn apply_arrivals(
    host: &PersonalSyncHost,
    sync: &owner_settings::SyncSettings,
    desired: &PairedNodes,
    applied: &mut PairedNodes,
) {
    let relayed: std::collections::BTreeMap<[u8; 32], Option<String>> = sync
        .paired_devices
        .iter()
        .filter_map(|device| {
            let node = owner_settings::parse_hex32(&device.node_id).ok()?;
            Some((node, device.prekey.clone()))
        })
        .collect();
    let arrivals: Vec<([u8; 32], Option<[u8; 32]>)> = desired
        .iter()
        .filter(|(node, _)| !applied.contains_key(*node))
        .map(|(node, root)| (*node, *root))
        .collect();
    for (node, root) in arrivals {
        match host.pair_node(node).await {
            Ok(()) => {
                applied.insert(node, root);
                admit_paired_reader(host, node, root).await;
                if let Some(prekey) = relayed.get(&node).cloned().flatten() {
                    relay_prekey(host, node, &prekey).await;
                }
                tracing::info!(
                    node = %owner_settings::hex32(&node),
                    "applied a newly paired device without a restart"
                );
            },
            Err(error) => tracing::warn!(
                %error,
                node = %owner_settings::hex32(&node),
                "could not apply a paired device"
            ),
        }
    }
}

async fn admit_paired_reader(host: &PersonalSyncHost, node: [u8; 32], root: Option<[u8; 32]>) {
    let Some(root) = root else { return };
    if let Err(error) = host.admit_reader(root, "paired device").await {
        tracing::warn!(
            %error,
            node = %owner_settings::hex32(&node),
            "could not admit the paired device as a reader"
        );
    }
}

async fn relay_prekey(host: &PersonalSyncHost, node: [u8; 32], prekey: &str) {
    let bundle = match owner_settings::parse_hex(prekey) {
        Ok(bundle) => bundle,
        Err(error) => {
            tracing::warn!(
                %error,
                node = %owner_settings::hex32(&node),
                "the paired device's recorded pre-key is unreadable"
            );
            return;
        },
    };
    if let Err(error) = host
        .author(vec![PersonalGraphEvent::PublishPrekey { bundle }])
        .await
    {
        tracing::warn!(
            %error,
            node = %owner_settings::hex32(&node),
            "could not relay the paired device's pre-key; it                                              stays reachable but unreadable until this succeeds"
        );
    }
}

async fn apply_departures(
    host: &PersonalSyncHost,
    desired: &PairedNodes,
    applied: &mut PairedNodes,
) {
    let departures: Vec<([u8; 32], Option<[u8; 32]>)> = applied
        .iter()
        .filter(|(node, _)| !desired.contains_key(*node))
        .map(|(node, root)| (*node, *root))
        .collect();
    for (node, root) in departures {
        if let Some(root) = root {
            match host.retire_reader(root).await {
                Ok(()) => tracing::info!(
                    node = %owner_settings::hex32(&node),
                    "retired the unpaired device's readership"
                ),
                Err(error) => {
                    tracing::warn!(
                        %error,
                        node = %owner_settings::hex32(&node),
                        "could not retire the unpaired device's readership; will retry"
                    );
                    continue;
                },
            }
        }
        match host.unpair_node(node).await {
            Ok(()) => {
                applied.remove(&node);
                tracing::info!(
                    node = %owner_settings::hex32(&node),
                    "dropped an unpaired device without a restart"
                );
            },
            Err(error) => tracing::warn!(
                %error,
                node = %owner_settings::hex32(&node),
                "could not drop an unpaired device"
            ),
        }
    }
}

async fn ensure_encryption(host: &PersonalSyncHost, sync: &owner_settings::SyncSettings) {
    if !sync.encrypted || host.is_keyed().await {
        return;
    }
    match host.key_group_exists().await {
        Ok(false) => match host.enable_encryption().await {
            Ok(()) => tracing::info!("encryption is on for this graph"),
            Err(error) => tracing::warn!(
                %error,
                "could not turn encryption on; this graph stays readable to every                              admitted device"
            ),
        },
        Ok(true) => {},
        Err(error) => {
            tracing::warn!(%error, "could not tell whether this graph has a key group")
        },
    }
}

async fn key_paired_devices(host: &PersonalSyncHost) {
    match host.key_paired_devices().await {
        Ok(0) => {},
        Ok(keyed) => tracing::info!(keyed, "keyed newly paired devices"),
        Err(error) => tracing::warn!(%error, "could not key paired devices this pass"),
    }
}

async fn give_permits(host: &PersonalSyncHost, sync: &owner_settings::SyncSettings) {
    let days = sync.permission_days.unwrap_or(crate::sync::shared_data::DEFAULT_DAYS);
    if let Err(reason) = host.give_permits(days).await {
        tracing::debug!(%reason, "no permissions given this pass");
    }
}

async fn refresh_peer_directory(
    host: &PersonalSyncHost,
    settings_file: &Path,
    sync: &owner_settings::SyncSettings,
    reported: &mut Option<Vec<(String, bool, bool)>>,
) {
    let peers = match host.known_peers().await {
        Ok(peers) => peers,
        Err(error) => {
            tracing::warn!(%error, "could not read the peer directory");
            return;
        },
    };
    for peer in peers.iter().filter(|peer| peer.connected) {
        refresh_dial_hint(host, settings_file, sync, peer.peer.to_bytes()).await;
    }
    let mut current: Vec<(String, bool, bool)> = peers
        .iter()
        .map(|peer| {
            (
                owner_settings::hex32(&peer.peer.to_bytes()),
                peer.reachable,
                peer.connected,
            )
        })
        .collect();
    current.sort();
    if reported.as_ref() == Some(&current) {
        return;
    }
    let addressed = current.iter().filter(|(_, ok, _)| *ok).count();
    let connected = current.iter().filter(|(_, _, live)| *live).count();
    tracing::info!(
        peers = current.len(),
        addressed,
        connected,
        detail = ?current,
        "personal sync peer directory changed"
    );
    match silence(current.len(), addressed, connected) {
        Some(Silence::Unfound) => tracing::info!(
            peers = current.len(),
            "no paired device has an address yet: local discovery has not \
             found one on this network, and no saved hint or relay names one"
        ),
        Some(Silence::Unanswered) => tracing::warn!(
            peers = current.len(),
            addressed,
            "no paired device has a live path: this host is \
             replicating nothing. Check a firewall on either \
             end, then whether a relay is configured and \
             reachable"
        ),
        None => {},
    }
    *reported = Some(current);
}

#[derive(Debug, PartialEq, Eq)]
enum Silence {
    Unfound,
    Unanswered,
}

fn silence(peers: usize, addressed: usize, connected: usize) -> Option<Silence> {
    if peers == 0 || connected > 0 {
        None
    } else if addressed == 0 {
        Some(Silence::Unfound)
    } else {
        Some(Silence::Unanswered)
    }
}

async fn refresh_dial_hint(
    host: &PersonalSyncHost,
    settings_file: &Path,
    sync: &owner_settings::SyncSettings,
    node: [u8; 32],
) {
    let ticket = match host.peer_ticket(node).await {
        Ok(Some(ticket)) => ticket,
        Ok(None) => return,
        Err(error) => {
            tracing::warn!(%error, "could not read a peer's current address");
            return;
        },
    };
    let node_hex = owner_settings::hex32(&node);
    let stored = sync
        .paired_devices
        .iter()
        .find(|device| device.node_id.eq_ignore_ascii_case(&node_hex))
        .and_then(|device| device.last_endpoint.as_deref());
    if stored == Some(ticket.as_str()) {
        return;
    }
    let recorded = OwnerSettings::update(settings_file, |latest| {
        Ok::<_, OwnerSettingsError>(
            latest
                .sync
                .as_mut()
                .is_some_and(|live| live.record_endpoint(&node, &ticket)),
        )
    });
    match recorded {
        Ok(true) => {
            tracing::info!(node = %node_hex, "recorded a fresh dial hint for a connected device")
        },
        Ok(false) => {},
        Err(error) => tracing::warn!(%error, "could not record a refreshed dial hint"),
    }
}

fn spawn_accept_watch(host: Arc<PersonalSyncHost>, surface: DeviceSurfaceHandle) {
    armillary::tasks::spawn_tracked(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            let decisions = surface.read().await.decisions.clone();
            let accepted = match decisions.lock() {
                Ok(mut queue) => std::mem::take(&mut *queue),
                Err(_) => {
                    tracing::warn!("transfer decisions are unreadable; accepts will not be served");
                    continue;
                },
            };
            for decision in accepted {
                match serve_accepted_transfer(&host, &decision).await {
                    Ok(released) => {
                        let blobs = released.len();
                        surface.write().await.released_blobs = released;
                        tracing::info!(
                            transfer = %decision.transfer_id,
                            blobs,
                            "accepted transfer is staged and released to the browser"
                        );
                    },
                    Err(error) => tracing::warn!(
                        transfer = %decision.transfer_id,
                        %error,
                        "accepted transfer could not be served; the offer remains"
                    ),
                }
            }
        }
    });
}

async fn serve_accepted_transfer(
    host: &PersonalSyncHost,
    decision: &TransferDecision,
) -> Result<Vec<(chirograph::ContentHash, Vec<u8>)>, DeviceSyncError> {
    let offers = host.offers().await.map_err(DeviceSyncError::Host)?;
    let offer = offers
        .into_iter()
        .find(|offer| offer.transfer_id.to_string() == decision.transfer_id)
        .ok_or_else(|| {
            DeviceSyncError::Host(PersonalSyncHostError::Transport(format!(
                "no offer named {} is addressed to this device",
                decision.transfer_id
            )))
        })?;
    let staging = muniment::BlobStore::new(muniment::MemoryBackend::new());
    let manifest = receive_transfer(host, &staging, &offer)
        .await
        .map_err(|error| {
            DeviceSyncError::Host(PersonalSyncHostError::Transport(error.to_string()))
        })?;
    released_blobs_for(host, &manifest)
        .await
        .map_err(|error| DeviceSyncError::Host(PersonalSyncHostError::Transport(error.to_string())))
}

fn spawn_card_refresh(host: Arc<PersonalSyncHost>, surface: DeviceSurfaceHandle) {
    let mut reported: Option<usize> = None;
    armillary::tasks::spawn_tracked(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            match host.supplemental_cards().await {
                Ok(snapshot) => {
                    if reported != Some(snapshot.len()) {
                        tracing::info!(cards = snapshot.len(), "personal graph projection changed");
                        reported = Some(snapshot.len());
                    }
                    surface.write().await.cards = snapshot;
                },
                Err(error) => tracing::warn!(%error, "personal sync projection refresh failed"),
            }
        }
    });
}

async fn stage_captures(
    host: &PersonalSyncHost,
    receipt: &crate::sync::receipts::PendingReceipt,
) -> Result<usize, String> {
    let captures = crate::sync::receipts::captures_in(&receipt.events);
    let mut staged = 0;
    for (name, expected) in captures {
        if host
            .blobs()
            .has(transport::BlobHash::from_bytes(expected))
            .await
            .map_err(|error| format!("{name}: {error}"))?
        {
            continue;
        }
        let path = receipt.source.join(&name);
        let bytes = std::fs::read(&path).map_err(|error| format!("{}: {error}", path.display()))?;
        let hash = host
            .blobs()
            .put_bytes(bytes)
            .await
            .map_err(|error| format!("{name}: {error}"))?;
        if hash.as_bytes() != &expected {
            return Err(format!(
                "{name}: bytes hash to {} but the receipt claims {}",
                owner_settings::hex32(hash.as_bytes()),
                owner_settings::hex32(&expected),
            ));
        }
        staged += 1;
    }
    Ok(staged)
}

const RECEIPT_POLL: std::time::Duration = std::time::Duration::from_secs(10);

fn spawn_receipt_intake(host: Arc<PersonalSyncHost>, inbox: PathBuf) {
    armillary::tasks::spawn_tracked(async move {
        loop {
            tokio::time::sleep(RECEIPT_POLL).await;
            let waiting = match crate::sync::receipts::claim_pending(&inbox) {
                Ok(waiting) if waiting.is_empty() => continue,
                Ok(waiting) => waiting,
                Err(error) => {
                    tracing::warn!(%error, inbox = %inbox.display(), "receipt intake scan failed");
                    continue;
                },
            };
            for claim in waiting {
                let path = claim.receipt().path.clone();
                match author_receipt_claim(&host, claim).await {
                    Ok(events) => tracing::info!(
                        events,
                        path = %path.display(),
                        "authored a receipt into the personal graph"
                    ),
                    Err(error) => tracing::warn!(
                        %error,
                        path = %path.display(),
                        "receipt intake incomplete; retaining claim for retry"
                    ),
                }
            }
        }
    });
}

async fn author_receipt_claim(
    host: &PersonalSyncHost,
    claim: crate::sync::receipts::ClaimedReceipt,
) -> Result<usize, String> {
    let receipt = claim.receipt();
    let events = receipt.events.len();
    stage_captures(host, receipt)
        .await
        .map_err(|error| format!("could not stage receipt captures: {error}"))?;
    host.author(receipt.events.clone())
        .await
        .map_err(|error| format!("could not author receipt: {error}"))?;
    claim.mark_applied().map_err(|error| {
        format!(
            "authored receipt but could not archive its claim; retry may repeat the turn: {error}"
        )
    })?;
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn receipt_host() -> (tempfile::TempDir, PersonalSyncHost) {
        let directory = tempfile::tempdir().unwrap();
        let identity = personae::InMemoryProvider::from_seed([0x83; 32]);
        let host = PersonalSyncHost::open_for(
            &identity,
            PersonalSyncHostConfig {
                graph: [0x84; 32],
                store_path: directory.path().join("receipts.redb"),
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
        (directory, host)
    }

    fn receipt_events(id: uuid::Uuid, title: &str) -> Vec<PersonalGraphEvent> {
        vec![
            PersonalGraphEvent::AddNode {
                id,
                address: format!("https://receipt.test/{id}"),
                title: title.into(),
            },
            PersonalGraphEvent::SetTitle {
                node: id,
                title: title.into(),
            },
        ]
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn receipt_authoring_acknowledges_only_the_claimed_version() {
        let (directory, host) = receipt_host().await;
        let inbox = crate::sync::receipts::inbox_dir(directory.path());
        let node = uuid::Uuid::from_u128(0x85);
        crate::sync::receipts::write_to_inbox(
            &inbox,
            node,
            directory.path(),
            &receipt_events(node, "original"),
        )
        .unwrap();
        let claim = crate::sync::receipts::claim_pending(&inbox)
            .unwrap()
            .pop()
            .unwrap();
        crate::sync::receipts::write_to_inbox(
            &inbox,
            node,
            directory.path(),
            &receipt_events(node, "corrected"),
        )
        .unwrap();

        assert_eq!(author_receipt_claim(&host, claim).await.unwrap(), 2);
        let cards = host.supplemental_cards().await.unwrap();
        assert!(cards.iter().any(|card| card.card.title == "original"));
        assert!(!cards.iter().any(|card| card.card.title == "corrected"));
        assert_eq!(crate::sync::receipts::pending(&inbox).unwrap().len(), 1);

        let claim = crate::sync::receipts::claim_pending(&inbox)
            .unwrap()
            .pop()
            .unwrap();
        author_receipt_claim(&host, claim).await.unwrap();
        assert!(
            host.supplemental_cards()
                .await
                .unwrap()
                .iter()
                .any(|card| card.card.title == "corrected")
        );
        assert!(
            crate::sync::receipts::claim_pending(&inbox)
                .unwrap()
                .is_empty()
        );
        host.close().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_receipt_capture_failure_retains_the_claim_without_authoring() {
        let (directory, host) = receipt_host().await;
        let inbox = crate::sync::receipts::inbox_dir(directory.path());
        let node = uuid::Uuid::from_u128(0x86);
        let mut events = receipt_events(node, "must not be authored");
        events.push(PersonalGraphEvent::SetFacet {
            node,
            facet: crate::sync::receipts::FACET_ARTIFACTS.into(),
            value: serde_json::json!([{"name":"absent.png", "blake3":"42".repeat(32)}]),
        });
        crate::sync::receipts::write_to_inbox(&inbox, node, directory.path(), &events).unwrap();
        let claim = crate::sync::receipts::claim_pending(&inbox)
            .unwrap()
            .pop()
            .unwrap();
        let path = claim.receipt().path.clone();
        assert!(
            author_receipt_claim(&host, claim)
                .await
                .unwrap_err()
                .contains("could not stage")
        );
        assert!(path.exists());
        assert!(
            !host
                .supplemental_cards()
                .await
                .unwrap()
                .iter()
                .any(|card| card.card.title == "must not be authored")
        );
        assert_eq!(
            crate::sync::receipts::claim_pending(&inbox).unwrap().len(),
            1
        );
        host.close().await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_device_paired_while_nothing_ran_is_introduced_once() {
        let (directory, host) = receipt_host().await;
        let theirs = personae::InMemoryProvider::from_seed([0xd7; 32]);
        let (node, root) = ([0xd6; 32], theirs.master_public_key().to_bytes());
        let seat = crate::sync::graph_keys::GraphKeyGroup::open(
            &theirs,
            [0x84; 32],
            &directory.path().join("theirs"),
        );
        let prekey = seat.unwrap().publish.unwrap().to_bytes().unwrap();
        let mut sync = owner_settings::SyncSettings::default();
        assert!(sync.pair(node, Some(root), "sibling", 1));
        sync.paired_devices[0].prekey = Some(prekey.iter().map(|byte| format!("{byte:02x}")).collect());
        let paired = paired_nodes_with_roots(&sync).unwrap();

        let mut applied = introduced(&host, &sync, paired.clone()).await;
        assert!(applied.is_empty());
        apply_arrivals(&host, &sync, &paired, &mut applied).await;
        assert_eq!(applied, paired);
        assert!(host.holds_prekey(&prekey).await.unwrap());

        host.retire_reader(root).await.unwrap();
        assert_eq!(introduced(&host, &sync, paired.clone()).await, paired);
        host.close().await.unwrap();
    }

    #[test]
    fn a_data_root_inside_the_vault_is_refused_by_name_and_left_alone() {
        let directory = tempfile::tempdir().unwrap();
        let vault = directory.path().join("vault");
        let current = owner_settings::default_data_root(directory.path());
        assert_eq!(
            resolve_data_root(directory.path(), &vault, None).unwrap(),
            current
        );
        let old = owner_settings::legacy_data_root(&vault);
        std::fs::create_dir_all(old.join("personal-sync")).unwrap();
        std::fs::write(old.join("personal-sync").join("graph.redb"), b"store").unwrap();
        let error = resolve_data_root(directory.path(), &vault, None)
            .unwrap_err()
            .to_string();
        assert!(error.contains(&old.display().to_string()), "{error}");
        assert!(error.contains("old form"), "{error}");
        assert_eq!(
            std::fs::read(old.join("personal-sync").join("graph.redb")).unwrap(),
            b"store"
        );
        assert!(!current.exists());
    }

    #[test]
    fn the_data_root_override_is_taken_as_given_and_skips_the_refusal() {
        let directory = tempfile::tempdir().unwrap();
        let vault = directory.path().join("vault");
        std::fs::create_dir_all(owner_settings::legacy_data_root(&vault)).unwrap();
        let chosen = directory.path().join("elsewhere");

        let resolved = resolve_data_root(directory.path(), &vault, Some(chosen.clone())).unwrap();
        assert_eq!(resolved, chosen);
        assert!(
            owner_settings::legacy_data_root(&vault).exists(),
            "an explicit --data-root must not move anything behind the \
             owner's back"
        );
    }

    #[test]
    fn a_graph_name_maps_to_one_id_and_different_names_do_not_collide() {
        assert_eq!(personal_graph_id("personal"), personal_graph_id("personal"));
        assert_ne!(personal_graph_id("personal"), personal_graph_id("scratch"));
    }

    #[test]
    fn silence_names_unfound_apart_from_unanswered() {
        assert_eq!(silence(0, 0, 0), None, "nothing paired is not silence");
        assert_eq!(silence(2, 2, 1), None, "one connected device is enough");
        assert_eq!(silence(2, 0, 0), Some(Silence::Unfound));
        assert_eq!(silence(2, 1, 0), Some(Silence::Unanswered));
    }

    #[test]
    fn initial_pairing_watch_state_retains_each_device_root() {
        let node = [0xd4; 32];
        let root = [0xd5; 32];
        let mut sync = owner_settings::SyncSettings::default();
        assert!(sync.pair(node, Some(root), "sibling", 1));

        let applied = paired_nodes_with_roots(&sync).unwrap();
        assert_eq!(applied.get(&node), Some(&Some(root)));
    }
}
