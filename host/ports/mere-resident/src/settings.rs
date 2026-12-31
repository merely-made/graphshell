use std::path::{Path, PathBuf};

use mesh::KeepBound;
use muniment::atomic_file::write_bytes_with_backup;
use personae::ProfileId;
use serde::{Deserialize, Serialize};

mod commit;

pub use commit::LoadedSettings;

pub fn default_app_dir() -> PathBuf {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    #[cfg(windows)]
    let name = "Graphshell";
    #[cfg(not(windows))]
    let name = "graphshell";
    base.join(name)
}

pub fn default_data_root(app_dir: &Path) -> PathBuf {
    app_dir.join("data")
}

pub fn legacy_data_root(vault_dir: &Path) -> PathBuf {
    vault_dir.join("graphshell-data")
}

pub fn settings_path(app_dir: &Path, profile: &ProfileId) -> PathBuf {
    app_dir
        .join("settings")
        .join(format!("{}.json", sanitize_profile(&profile.0)))
}

pub(crate) fn sanitize_profile(profile: &str) -> String {
    let cleaned: String = profile
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "default".to_string()
    } else {
        cleaned
    }
}

#[derive(Debug, thiserror::Error)]
pub enum OwnerSettingsError {
    #[error("owner settings at {path}: {message}")]
    File { path: String, message: String },
    #[error(
        "owner settings at {path} changed since they were loaded; \
         reload them and reapply the edit"
    )]
    Conflict { path: String },
    #[error("owner settings: {value:?} is not a 64-character hex key")]
    NotHex { value: String },
    #[error(
        "{path} is in an old form this build does not read (the data root inside \
         the Personae vault); it is left as it is"
    )]
    OldDataRoot { path: String },
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct OwnerSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub device_label: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub projection_providers: Vec<ProjectionProviderSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applications: Option<Vec<ostiary::declaration::AppGrant>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub refused_applications: Vec<ostiary::app_admission::AppId>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub coop_relay_urls: Vec<String>,
    /// A Reticulum TCP interface through which this device reads Micron pages.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reticulum_address: Option<std::net::SocketAddr>,
    pub sync: Option<SyncSettings>,
    #[serde(default, alias = "knot", skip_serializing_if = "Option::is_none")]
    pub supervised: Option<SupervisedAppSettings>,
    pub distillery: Option<DistilleryLaneSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inference: Option<InferenceLaneSettings>,
    #[serde(skip_serializing_if = "ReservoirLaneSettings::is_default")]
    pub reservoir: ReservoirLaneSettings,
    #[serde(skip_serializing_if = "ResidentContentSettings::is_default")]
    pub content: ResidentContentSettings,
    #[serde(skip_serializing_if = "crate::friend_reading::FriendReadingSettings::is_default")]
    pub friend_reading: crate::friend_reading::FriendReadingSettings,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub i2p: Option<crate::resident_holder::I2pSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub holder: Option<crate::resident_holder::HolderLaneSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub releases: Option<crate::resident_releases::ReleaseLaneSettings>,
    #[serde(skip_serializing_if = "crate::resident_pages::PublishedPagesSettings::is_default")]
    pub published_pages: crate::resident_pages::PublishedPagesSettings,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct InferenceLaneSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding: Option<distillery::inference_protocol::recall::EmbeddingRecallSettings>,
    #[serde(default)]
    pub recall: distillery::inference_protocol::recall::RecallConfig,
    pub model: InferenceModelSettings,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct InferenceWeightCacheSettings {
    #[serde(default)]
    pub host_bytes: u64,
    #[serde(default)]
    pub device_layer_bytes: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum InferenceModelSettings {
    Stub,
    Library {
        row: String,
        device: InferenceDeviceSettings,
        max_tokens: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        weight_cache: Option<InferenceWeightCacheSettings>,
    },
    Automatic {
        row: String,
        device: InferenceDeviceSettings,
        max_tokens: usize,
        stages: distillery::inference_protocol::AutomaticStageSettings,
    },
}

impl InferenceModelSettings {
    pub fn library(&self) -> Option<(&str, InferenceDeviceSettings, usize)> {
        match self {
            Self::Stub => None,
            Self::Library {
                row,
                device,
                max_tokens,
                ..
            }
            | Self::Automatic {
                row,
                device,
                max_tokens,
                ..
            } => Some((row, *device, *max_tokens)),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum InferenceDeviceSettings {
    Cpu,
    Gpu,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DistilleryLaneSettings {
    pub tick_every_ms: u64,
    #[serde(deserialize_with = "required_option")]
    pub maintenance_every_ms: Option<u64>,
    pub blob_gc_every_ms: u64,
    pub collect_after_checkpoint: bool,
    pub retention_revision: String,
    pub promised_floor: String,
    pub privacy_ceiling: String,
    pub erase_terminal_at_checkpoint: bool,
    pub max_skew_ms: u64,
    #[serde(deserialize_with = "required_option")]
    pub trainer: Option<TrainerLaneSettings>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accept_personas: Vec<String>,
    #[serde(default = "redial_ceiling_secs")]
    pub redial_ceiling_secs: u64,
}

fn redial_ceiling_secs() -> u64 {
    murm_sync::REDIAL_CEILING.as_secs()
}

impl DistilleryLaneSettings {
    pub fn accepted_personas(&self) -> Result<Vec<[u8; 32]>, String> {
        self.accept_personas
            .iter()
            .map(|entry| {
                insigne::document::did_key::public_key_from_did_key(entry.trim()).map_err(
                    |error| format!("distillery.accept_personas: {entry:?} is not a did:key: {error}"),
                )
            })
            .collect()
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.tick_every_ms == 0 {
            return Err("distillery.tick_every_ms must be greater than zero".into());
        }
        if self.maintenance_every_ms == Some(0) {
            return Err(
                "distillery.maintenance_every_ms must be greater than zero when stated \
                 (use null to leave maintenance an explicit command)"
                    .into(),
            );
        }
        if self.blob_gc_every_ms == 0 {
            return Err("distillery.blob_gc_every_ms must be greater than zero".into());
        }
        self.retention_revision_bytes()?;
        parse_keep_bound(&self.promised_floor, "distillery.promised_floor")?;
        parse_keep_bound(&self.privacy_ceiling, "distillery.privacy_ceiling")?;
        if let Some(trainer) = &self.trainer {
            trainer.validate()?;
        }
        self.accepted_personas()?;
        Ok(())
    }

    pub fn retention_revision_bytes(&self) -> Result<[u8; 32], String> {
        parse_hex32(&self.retention_revision).map_err(|_| {
            format!(
                "distillery.retention_revision must be exactly 64 hex characters (got {:?})",
                self.retention_revision
            )
        })
    }
}

fn required_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(deserializer)
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TrainerLaneSettings {
    pub device: String,
    pub library_root: Option<PathBuf>,
}

impl TrainerLaneSettings {
    pub fn validate(&self) -> Result<(), String> {
        match self.device.trim() {
            "cpu" | "gpu" => Ok(()),
            other => Err(format!(
                "distillery.trainer.device must be \"cpu\" or \"gpu\" (got {other:?}): the \
                 device vocabulary is closed, and a word this lane has no meaning for \
                 cannot be honoured by guessing at it. Whether \"gpu\" is answerable is a \
                 question this build and this machine answer at composition. Say \"cpu\" \
                 or \"gpu\", or set distillery.trainer to null."
            )),
        }
    }
}

pub fn parse_keep_bound(value: &str, field: &str) -> Result<KeepBound, String> {
    match value.trim() {
        "forever" => Ok(KeepBound::Forever),
        "until-checkpoint" => Ok(KeepBound::UntilCheckpoint),
        other => other.parse::<u64>().map(KeepBound::ForAgeMs).map_err(|_| {
            format!(
                "{field} must be \"forever\", \"until-checkpoint\", or a whole number of \
                 milliseconds (got {other:?})"
            )
        }),
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ResidentContentSettings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retained_persona: Option<personae::PersonaId>,
    pub root: Option<PathBuf>,
    pub gc_interval_seconds: u64,
    pub domain_cache_bytes: u64,
}

impl ResidentContentSettings {
    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
}

impl Default for ResidentContentSettings {
    fn default() -> Self {
        Self {
            retained_persona: None,
            root: None,
            gc_interval_seconds: 300,
            domain_cache_bytes: 256 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ReservoirLaneSettings {
    pub enabled: bool,
    pub persona: Option<personae::PersonaId>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub domain_vaults: std::collections::BTreeMap<String, PathBuf>,
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub causal_domains: std::collections::BTreeSet<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub open_web_addresses: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub turnstone_view_handoff: bool,
}

impl ReservoirLaneSettings {
    pub fn handlers(&self) -> graphshell_host::handlers::HandlerRegistry {
        graphshell_host::handlers::HandlerRegistry::new(
            self.open_web_addresses
                .then(graphshell_host::handlers::web_browser_handler)
                .into_iter()
                .collect(),
        )
    }

    pub fn is_default(&self) -> bool {
        self == &Self::default()
    }
}

impl Default for ReservoirLaneSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            persona: None,
            domain_vaults: Default::default(),
            causal_domains: Default::default(),
            open_web_addresses: false,
            turnstone_view_handoff: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct SupervisedAppSettings {
    pub app: String,
    pub command: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SupervisedRecord {
    Current(SupervisedCurrent),
    LegacyKnot(LegacyKnotSettings),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SupervisedCurrent {
    app: String,
    command: String,
    #[serde(default)]
    args: Vec<String>,
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct LegacyKnotSettings {
    persona: String,
    device_label: String,
    evidence_root: Option<PathBuf>,
    max_artifact_bytes: u64,
    #[allow(dead_code)]
    max_source_bytes: u64,
}

impl Default for LegacyKnotSettings {
    fn default() -> Self {
        Self {
            persona: String::new(),
            device_label: "graphshell-device".into(),
            evidence_root: None,
            max_artifact_bytes: 64 * 1024 * 1024,
            max_source_bytes: 8 * 1024 * 1024,
        }
    }
}

impl<'de> Deserialize<'de> for SupervisedAppSettings {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match SupervisedRecord::deserialize(deserializer)? {
            SupervisedRecord::Current(current) => Self {
                app: current.app,
                command: current.command,
                args: current.args,
            },
            SupervisedRecord::LegacyKnot(legacy) => {
                let mut args = vec!["{data_root}".to_string()];
                if !legacy.persona.trim().is_empty() {
                    args.push(legacy.persona.trim().to_string());
                }
                args.extend([
                    "--label".into(),
                    legacy.device_label,
                    "--door-custody".into(),
                    "--max-artifact-bytes".into(),
                    legacy.max_artifact_bytes.to_string(),
                ]);
                if let Some(root) = legacy.evidence_root {
                    args.extend(["--evidence-root".into(), root.display().to_string()]);
                }
                Self {
                    app: "knot-editor".into(),
                    command: "knot_sync_host".into(),
                    args,
                }
            },
        })
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct SyncSettings {
    pub graph: String,
    pub store_path: Option<PathBuf>,
    pub roster_roots: Vec<String>,
    pub paired_devices: Vec<PairedDevice>,
    pub lanes: LaneSettings,
    #[serde(default)]
    pub encrypted: bool,
    pub relay_urls: Vec<String>,
    /// How many days a joined machine may go on without meeting the main one. 30 if unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permission_days: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PairedDevice {
    pub node_id: String,
    #[serde(default)]
    pub root: Option<String>,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub added_ms: u64,
    #[serde(default)]
    pub pairing_id: Option<String>,
    #[serde(default)]
    pub last_endpoint: Option<String>,
    #[serde(default)]
    pub prekey: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct LaneSettings {
    pub facets: Vec<String>,
    pub access_records: bool,
    pub saved_scenes: bool,
    pub handler_preferences: bool,
    pub blob_availability: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ProjectionProviderSettings {
    pub provider: String,
    pub route: String,
    pub viewers: Vec<String>,
    pub max_sessions: usize,
    pub timeout_ms: u64,
}

impl ProjectionProviderSettings {
    pub fn permission(&self) -> Result<crate::door::projection_offers::ProviderPermission, String> {
        use ostiary::app_admission::{AppId, AppRouteId};
        Ok(crate::door::projection_offers::ProviderPermission {
            provider: AppId::new(&self.provider),
            route: AppRouteId::new(&self.route).map_err(|error| error.to_string())?,
            viewers: self.viewers.iter().map(AppId::new).collect(),
            max_sessions: self.max_sessions,
            timeout: std::time::Duration::from_millis(self.timeout_ms),
        })
    }
}

impl OwnerSettings {
    pub fn application_grants(
        &self,
    ) -> Result<Vec<ostiary::declaration::AppGrant>, crate::applications::ApplicationPolicyError> {
        let mut grants = self.applications.clone().unwrap_or_default();
        grants.push(crate::applications::resident_grant());
        crate::applications::validated(grants)
    }

    pub fn coop_relays(&self) -> Result<Vec<transport::RelayUrl>, transport::TransportError> {
        murm_sync::overlay::HostPolicy::parse_relay_urls(
            self.coop_relay_urls.iter().map(String::as_str),
        )
    }

    pub fn load(path: &Path) -> Result<Self, OwnerSettingsError> {
        Self::load_for_commit(path).map(|loaded| loaded.settings)
    }

    pub fn save(&self, path: &Path) -> Result<(), OwnerSettingsError> {
        let document = self.document(path)?;
        write_bytes_with_backup(path, &document).map_err(|error| OwnerSettingsError::File {
            path: path.display().to_string(),
            message: error.to_string(),
        })
    }

    fn document(&self, path: &Path) -> Result<Vec<u8>, OwnerSettingsError> {
        let mut text =
            serde_json::to_string_pretty(self).map_err(|error| OwnerSettingsError::File {
                path: path.display().to_string(),
                message: error.to_string(),
            })?;
        text.push('\n');
        Ok(text.into_bytes())
    }
}

impl SyncSettings {
    pub fn roster_root_keys(&self) -> Result<Vec<[u8; 32]>, OwnerSettingsError> {
        self.roster_roots
            .iter()
            .map(|root| parse_hex32(root))
            .chain(
                self.paired_devices
                    .iter()
                    .filter_map(|device| device.root.as_deref())
                    .map(parse_hex32),
            )
            .collect()
    }

    pub fn receive_only_devices(&self) -> Vec<&PairedDevice> {
        self.paired_devices
            .iter()
            .filter(|device| device.root.is_none())
            .collect()
    }

    pub fn paired_node_keys(&self) -> Result<Vec<[u8; 32]>, OwnerSettingsError> {
        self.paired_devices
            .iter()
            .map(|device| parse_hex32(&device.node_id))
            .collect()
    }

    pub fn pair(
        &mut self,
        node_id: [u8; 32],
        root: Option<[u8; 32]>,
        label: &str,
        at_ms: u64,
    ) -> bool {
        self.pair_with_prekey(node_id, root, label, at_ms, None)
    }

    pub fn pair_with_prekey(
        &mut self,
        node_id: [u8; 32],
        root: Option<[u8; 32]>,
        label: &str,
        at_ms: u64,
        prekey: Option<String>,
    ) -> bool {
        let node_id = hex32(&node_id);
        if self
            .paired_devices
            .iter()
            .any(|device| device.node_id.eq_ignore_ascii_case(&node_id))
        {
            return false;
        }
        self.paired_devices.push(PairedDevice {
            node_id,
            root: root.map(|root| hex32(&root)),
            label: label.to_string(),
            added_ms: at_ms,
            pairing_id: Some(uuid::Uuid::new_v4().to_string()),
            last_endpoint: None,
            prekey: prekey.filter(|prekey| !prekey.trim().is_empty()),
        });
        true
    }

    pub fn record_endpoint(&mut self, node_id: &[u8; 32], ticket: &str) -> bool {
        let node_id = hex32(node_id);
        for device in &mut self.paired_devices {
            if device.node_id.eq_ignore_ascii_case(&node_id) {
                if device.last_endpoint.as_deref() == Some(ticket) {
                    return false;
                }
                device.last_endpoint = Some(ticket.to_string());
                return true;
            }
        }
        false
    }

    pub fn unpair(&mut self, node_id: [u8; 32]) -> bool {
        let node_id = hex32(&node_id);
        let before = self.paired_devices.len();
        self.paired_devices
            .retain(|device| !device.node_id.eq_ignore_ascii_case(&node_id));
        self.paired_devices.len() != before
    }
}

#[derive(Clone, Debug, Default)]
pub struct SyncOverrides {
    pub graph: Option<String>,
    pub store_path: Option<PathBuf>,
    pub roster_roots: Vec<String>,
    pub paired_nodes: Vec<String>,
    pub relay_urls: Vec<String>,
    pub facets: Vec<String>,
    pub access_records: bool,
    pub saved_scenes: bool,
    pub handler_preferences: bool,
    pub blob_availability: bool,
}

impl SyncOverrides {
    pub fn is_empty(&self) -> bool {
        self.graph.is_none()
            && self.store_path.is_none()
            && self.roster_roots.is_empty()
            && self.paired_nodes.is_empty()
            && self.relay_urls.is_empty()
            && self.facets.is_empty()
            && !self.access_records
            && !self.saved_scenes
            && !self.handler_preferences
            && !self.blob_availability
    }
}

impl SyncSettings {
    pub fn with_overrides(mut self, overrides: SyncOverrides) -> Self {
        if let Some(graph) = overrides.graph {
            self.graph = graph;
        }
        if overrides.store_path.is_some() {
            self.store_path = overrides.store_path;
        }
        if !overrides.roster_roots.is_empty() {
            self.roster_roots = overrides.roster_roots;
        }
        if !overrides.relay_urls.is_empty() {
            self.relay_urls = overrides.relay_urls;
        }
        if !overrides.paired_nodes.is_empty() {
            self.paired_devices = overrides
                .paired_nodes
                .into_iter()
                .map(|node_id| PairedDevice {
                    node_id,
                    root: None,
                    label: String::new(),
                    added_ms: 0,
                    pairing_id: None,
                    last_endpoint: None,
                    prekey: None,
                })
                .collect();
        }
        if !overrides.facets.is_empty() {
            self.lanes.facets = overrides.facets;
        }
        self.lanes.access_records |= overrides.access_records;
        self.lanes.saved_scenes |= overrides.saved_scenes;
        self.lanes.handler_preferences |= overrides.handler_preferences;
        self.lanes.blob_availability |= overrides.blob_availability;
        self
    }
}

pub fn resolve_sync(
    stored: Option<SyncSettings>,
    overrides: SyncOverrides,
) -> Option<SyncSettings> {
    match (stored, overrides.is_empty()) {
        (None, true) => None,
        (stored, _) => {
            let resolved = stored.unwrap_or_default().with_overrides(overrides);
            if resolved.graph.trim().is_empty() {
                None
            } else {
                Some(resolved)
            }
        },
    }
}

pub fn refuse_old_data_root(vault_dir: &Path) -> Result<(), OwnerSettingsError> {
    let old = legacy_data_root(vault_dir);
    if old.exists() {
        return Err(OwnerSettingsError::OldDataRoot {
            path: old.display().to_string(),
        });
    }
    Ok(())
}

pub fn parse_hex32(value: &str) -> Result<[u8; 32], OwnerSettingsError> {
    let value = value.trim();
    if value.len() != 64 || !value.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(OwnerSettingsError::NotHex {
            value: value.to_string(),
        });
    }
    let mut out = [0u8; 32];
    for (index, slot) in out.iter_mut().enumerate() {
        let byte = &value[index * 2..index * 2 + 2];
        *slot = u8::from_str_radix(byte, 16).map_err(|_| OwnerSettingsError::NotHex {
            value: value.to_string(),
        })?;
    }
    Ok(out)
}

pub fn parse_hex(value: &str) -> Result<Vec<u8>, OwnerSettingsError> {
    let value = value.trim();
    if value.is_empty()
        || !value.len().is_multiple_of(2)
        || !value.chars().all(|c| c.is_ascii_hexdigit())
    {
        return Err(OwnerSettingsError::NotHex {
            value: value.to_string(),
        });
    }
    (0..value.len() / 2)
        .map(|index| {
            u8::from_str_radix(&value[index * 2..index * 2 + 2], 16).map_err(|_| {
                OwnerSettingsError::NotHex {
                    value: value.to_string(),
                }
            })
        })
        .collect()
}

pub fn hex32(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_old_knot_setting_reads_as_the_supervised_application_for_one_release() {
        let legacy: OwnerSettings = serde_json::from_str(
            r#"{"knot": {"persona": "00000000-0000-0000-0000-000000000042",
                          "device_label": "study", "max_artifact_bytes": 4096}}"#,
        )
        .unwrap();
        let supervised = legacy.supervised.clone().expect("read as supervised");
        assert_eq!(supervised.app, "knot-editor");
        assert_eq!(supervised.command, "knot_sync_host");
        assert_eq!(
            supervised.args,
            [
                "{data_root}",
                "00000000-0000-0000-0000-000000000042",
                "--label",
                "study",
                "--door-custody",
                "--max-artifact-bytes",
                "4096",
            ]
        );
        let written = serde_json::to_string(&legacy).unwrap();
        assert!(written.contains("\"supervised\"") && !written.contains("\"knot\""), "{written}");
        let again: OwnerSettings = serde_json::from_str(&written).unwrap();
        assert_eq!(again.supervised, legacy.supervised);
        assert!(serde_json::from_str::<OwnerSettings>(r#"{"supervised": {"app": "a", "command": "c", "extra": 1}}"#).is_err());
    }
    use super::*;

    #[test]
    fn co_op_relays_are_explicit_persisted_and_invalid_choices_are_refused() {
        let default: OwnerSettings = serde_json::from_str("{}").unwrap();
        assert!(default.coop_relays().unwrap().is_empty());
        assert!(
            serde_json::to_value(&default)
                .unwrap()
                .get("coop_relay_urls")
                .is_none()
        );
        let chosen: OwnerSettings =
            serde_json::from_str(r#"{"coop_relay_urls":["http://127.0.0.1:3340/"]}"#).unwrap();
        let reopened: OwnerSettings =
            serde_json::from_slice(&serde_json::to_vec(&chosen).unwrap()).unwrap();
        assert_eq!(
            reopened.coop_relays().unwrap()[0].to_string(),
            "http://127.0.0.1:3340/"
        );
        let invalid: OwnerSettings =
            serde_json::from_str(r#"{"coop_relay_urls":["not a relay URL"]}"#).unwrap();
        assert!(invalid.coop_relays().is_err());
    }

    #[test]
    fn a_missing_file_is_empty_settings_but_a_malformed_one_is_an_error() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings").join("default.json");
        assert_eq!(
            OwnerSettings::load(&path).unwrap(),
            OwnerSettings::default()
        );

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"{ not json").unwrap();
        assert!(
            OwnerSettings::load(&path).is_err(),
            "a malformed file must not silently read as defaults: that would \
             turn lanes off and drop paired devices without saying so"
        );
    }

    #[test]
    fn a_typo_in_a_lane_name_is_refused_rather_than_ignored() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("default.json");
        std::fs::write(
            &path,
            br#"{"sync":{"graph":"personal","lanes":{"access_record":true}}}"#,
        )
        .unwrap();
        assert!(
            OwnerSettings::load(&path).is_err(),
            "a misspelled lane key must fail loudly; silently ignoring it \
             would leave the owner believing a lane was configured"
        );
    }

    #[test]
    fn turnstone_view_handoff_requires_an_owner_setting() {
        let old: OwnerSettings = serde_json::from_str(r#"{"reservoir":{"enabled":true}}"#).unwrap();
        assert!(!old.reservoir.turnstone_view_handoff);
        let opted_in: OwnerSettings =
            serde_json::from_str(r#"{"reservoir":{"turnstone_view_handoff":true}}"#).unwrap();
        assert!(opted_in.reservoir.turnstone_view_handoff);
        assert_eq!(
            serde_json::from_value::<OwnerSettings>(serde_json::to_value(&opted_in).unwrap())
                .unwrap(),
            opted_in
        );
    }

    #[test]
    fn browser_handoff_is_explicit_and_round_trips_in_owner_settings() {
        assert!(
            OwnerSettings::default()
                .reservoir
                .handlers()
                .actions_for(kernel::address::AddressKind::Http)
                .is_empty()
        );
        let settings: OwnerSettings =
            serde_json::from_str(r#"{"reservoir":{"open_web_addresses":true}}"#).unwrap();
        assert_eq!(
            settings
                .reservoir
                .handlers()
                .actions_for(kernel::address::AddressKind::Http),
            vec![graphshell_host::handlers::web_browser_handler().advertised_action()]
        );
        assert!(
            settings
                .reservoir
                .handlers()
                .actions_for(kernel::address::AddressKind::File)
                .is_empty()
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("owner.json");
        settings.save(&path).unwrap();
        assert_eq!(OwnerSettings::load(&path).unwrap(), settings);
    }

    #[test]
    fn projection_provider_permissions_are_explicit_and_round_trip() {
        let configured = serde_json::json!({"projection_providers": [{
            "provider": "knot-editor", "route": "documents",
            "viewers": ["turnstone"], "max_sessions": 4, "timeout_ms": 5000
        }]});
        let settings: OwnerSettings = serde_json::from_value(configured.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(&settings).unwrap()["projection_providers"],
            configured["projection_providers"]
        );
        assert!(
            serde_json::to_value(OwnerSettings::default())
                .unwrap()
                .get("projection_providers")
                .is_none()
        );
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("owner.json");
        settings.save(&path).unwrap();
        assert_eq!(OwnerSettings::load(&path).unwrap(), settings);
    }

    #[test]
    fn settings_round_trip_and_the_write_replaces_the_previous_file() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings").join("work.json");
        let mut settings = OwnerSettings {
            device_label: None,
            projection_providers: Vec::new(),
            applications: None,
            refused_applications: Vec::new(),
            coop_relay_urls: Vec::new(),
            reticulum_address: None,
            sync: Some(SyncSettings {
                graph: "personal".into(),
                lanes: LaneSettings {
                    blob_availability: true,
                    ..LaneSettings::default()
                },
                ..SyncSettings::default()
            }),
            supervised: None,
            distillery: None,
            inference: None,
            reservoir: ReservoirLaneSettings::default(),
            friend_reading: Default::default(),
            content: ResidentContentSettings::default(),
            holder: Some(crate::resident_holder::HolderLaneSettings::default()),
            releases: Some(crate::resident_releases::ReleaseLaneSettings::default()),
            published_pages: Default::default(),
            i2p: None,
        };
        settings.save(&path).unwrap();
        assert_eq!(OwnerSettings::load(&path).unwrap(), settings);

        settings.sync.as_mut().unwrap().graph = "second".into();
        settings.save(&path).unwrap();
        assert_eq!(OwnerSettings::load(&path).unwrap(), settings);
        assert!(
            !path.with_extension("json.tmp").exists(),
            "the temporary file must not survive a successful write"
        );
    }

    #[test]
    fn a_stale_legacy_temp_path_does_not_block_or_get_touched_by_save() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("settings").join("work.json");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let stale_temp = path.with_extension("json.tmp");
        std::fs::create_dir(&stale_temp).unwrap();
        let sentinel = stale_temp.join("preserve-me");
        std::fs::write(&sentinel, b"stale temp data").unwrap();

        let settings = OwnerSettings::default();
        settings.save(&path).unwrap();

        assert_eq!(OwnerSettings::load(&path).unwrap(), settings);
        assert!(std::fs::read(&path).unwrap().ends_with(b"\n"));
        assert_eq!(std::fs::read(&sentinel).unwrap(), b"stale temp data");
    }

    #[test]
    fn pairing_is_idempotent_and_keyed_on_the_node_id() {
        let mut sync = SyncSettings::default();
        assert!(sync.pair([0x11; 32], Some([0xb1; 32]), "qpc", 100));
        assert!(
            !sync.pair([0x11; 32], Some([0xb1; 32]), "qpc renamed", 200),
            "re-pairing the same device must not add a second entry"
        );
        assert!(sync.pair([0x22; 32], None, "laptop", 300));
        assert_eq!(sync.paired_devices.len(), 2);
        assert_eq!(
            sync.paired_node_keys().unwrap(),
            vec![[0x11; 32], [0x22; 32]]
        );
    }

    #[test]
    fn pairing_mints_an_identity_and_repairing_mints_a_fresh_one() {
        let mut sync = SyncSettings::default();
        sync.pair([0x41; 32], None, "first", 100);
        let first = sync.paired_devices[0]
            .pairing_id
            .clone()
            .expect("a recorded pairing mints an id");
        assert!(sync.unpair([0x41; 32]));
        sync.pair([0x41; 32], None, "again", 200);
        let second = sync.paired_devices[0]
            .pairing_id
            .clone()
            .expect("re-pairing mints again");
        assert_ne!(first, second, "re-pair must not revive the old pairing id");
    }

    #[test]
    fn a_record_written_before_the_new_fields_still_loads() {
        let json = r#"{"sync":{"graph":"personal","paired_devices":[
            {"node_id":"aa","root":null,"label":"old","added_ms":5}]}}"#;
        let parsed: OwnerSettings = serde_json::from_str(json).unwrap();
        let device = &parsed.sync.as_ref().unwrap().paired_devices[0];
        assert_eq!(device.pairing_id, None);
        assert_eq!(device.last_endpoint, None);
    }

    #[test]
    fn the_reservoir_lane_is_on_unless_the_owner_turns_it_off() {
        let absent: OwnerSettings = serde_json::from_str("{}").unwrap();
        assert!(absent.reservoir.enabled);
        assert_eq!(absent.reservoir.persona, None);
        assert!(
            serde_json::to_value(&absent)
                .unwrap()
                .get("reservoir")
                .is_none(),
            "the default is never written back, so older files stay unchanged"
        );

        let off: OwnerSettings =
            serde_json::from_str(r#"{"reservoir":{"enabled":false}}"#).unwrap();
        assert!(!off.reservoir.enabled);
        let written = serde_json::to_value(&off).unwrap();
        assert_eq!(
            written["reservoir"]["enabled"], false,
            "an opt-out survives"
        );
    }

    #[test]
    fn a_dial_hint_is_recorded_once_per_value_and_only_for_paired_devices() {
        let mut sync = SyncSettings::default();
        sync.pair([0x51; 32], None, "sibling", 100);
        assert!(sync.record_endpoint(&[0x51; 32], "endpoint-ticket-one"));
        assert!(
            !sync.record_endpoint(&[0x51; 32], "endpoint-ticket-one"),
            "an unchanged hint must report no change, so the caller does not \
             rewrite the file every poll"
        );
        assert!(sync.record_endpoint(&[0x51; 32], "endpoint-ticket-two"));
        assert_eq!(
            sync.paired_devices[0].last_endpoint.as_deref(),
            Some("endpoint-ticket-two")
        );
        assert!(
            !sync.record_endpoint(&[0x52; 32], "endpoint-ticket-three"),
            "a hint for an unpaired node has nowhere to live"
        );
    }

    #[test]
    fn a_profile_id_cannot_escape_the_settings_directory() {
        let app = Path::new("/app");
        let escaped = settings_path(app, &ProfileId("../../evil".into()));
        assert_eq!(
            escaped,
            app.join("settings").join("______evil.json"),
            "path separators and dots must not survive into the filename"
        );
        assert_eq!(
            settings_path(app, &ProfileId(String::new())),
            app.join("settings").join("default.json")
        );
    }

    #[test]
    fn an_argument_wins_over_the_file_but_a_lane_flag_only_turns_a_lane_on() {
        let stored = SyncSettings {
            graph: "personal".into(),
            lanes: LaneSettings {
                access_records: true,
                blob_availability: false,
                ..LaneSettings::default()
            },
            ..SyncSettings::default()
        };
        let resolved = resolve_sync(
            Some(stored),
            SyncOverrides {
                graph: Some("scratch".into()),
                blob_availability: true,
                ..SyncOverrides::default()
            },
        )
        .unwrap();

        assert_eq!(resolved.graph, "scratch", "an argument overrides the file");
        assert!(resolved.lanes.blob_availability, "a flag turns a lane on");
        assert!(
            resolved.lanes.access_records,
            "a lane enabled in the file stays on: the flags have no negative \
             form, so absence of a flag must not silently disable a lane"
        );
    }

    #[test]
    fn sync_stays_off_without_a_graph_from_either_source() {
        assert!(resolve_sync(None, SyncOverrides::default()).is_none());
        assert!(
            resolve_sync(
                None,
                SyncOverrides {
                    blob_availability: true,
                    ..SyncOverrides::default()
                }
            )
            .is_none(),
            "a lane flag alone must not start sync: there is no graph to join"
        );
        assert!(
            resolve_sync(
                None,
                SyncOverrides {
                    graph: Some("personal".into()),
                    ..SyncOverrides::default()
                }
            )
            .is_some(),
            "a graph named on the command line enables sync with no file"
        );
    }

    fn distillery_lane() -> DistilleryLaneSettings {
        DistilleryLaneSettings {
            tick_every_ms: 250,
            maintenance_every_ms: Some(60_000),
            blob_gc_every_ms: 300_000,
            collect_after_checkpoint: true,
            retention_revision: "11".repeat(32),
            promised_floor: "forever".into(),
            privacy_ceiling: "until-checkpoint".into(),
            erase_terminal_at_checkpoint: true,
            max_skew_ms: 60_000,
            trainer: None,
            accept_personas: Vec::new(),
            redial_ceiling_secs: 600,
        }
    }

    #[test]
    fn the_distillery_lane_round_trips_and_stays_absent_when_unconfigured() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("works.json");
        let settings = OwnerSettings {
            distillery: Some(distillery_lane()),
            ..OwnerSettings::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(OwnerSettings::load(&path).unwrap(), settings);

        let empty = OwnerSettings::default();
        assert!(
            empty.distillery.is_none(),
            "an unconfigured profile must not acquire a works lane by default"
        );
        let blank = directory.path().join("blank.json");
        empty.save(&blank).unwrap();
        assert_eq!(OwnerSettings::load(&blank).unwrap().distillery, None);
    }

    #[test]
    fn a_typo_in_a_distillery_field_is_refused_rather_than_ignored() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("typo.json");
        let mut json = serde_json::to_value(OwnerSettings {
            distillery: Some(distillery_lane()),
            ..OwnerSettings::default()
        })
        .unwrap();
        let lane = json["distillery"].as_object_mut().unwrap();
        let value = lane.remove("tick_every_ms").unwrap();
        lane.insert("tick_ever_ms".into(), value);
        std::fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();

        assert!(
            OwnerSettings::load(&path).is_err(),
            "a misspelled cadence must fail loudly; silently ignoring it would \
             leave the owner believing they had set one"
        );
    }

    #[test]
    fn a_revision_that_is_not_a_key_is_refused() {
        let mut lane = distillery_lane();
        lane.retention_revision = "not-hex".into();
        let refusal = lane.validate().expect_err("a governance tag is 32 bytes");
        assert!(refusal.contains("retention_revision"), "{refusal}");

        lane.retention_revision = "11".repeat(31);
        assert!(
            lane.validate().is_err(),
            "a short revision must not be zero-padded into a different one"
        );
    }

    #[test]
    fn retention_bounds_come_from_a_closed_vocabulary() {
        assert_eq!(
            parse_keep_bound("forever", "field"),
            Ok(mesh::KeepBound::Forever)
        );
        assert_eq!(
            parse_keep_bound("until-checkpoint", "field"),
            Ok(mesh::KeepBound::UntilCheckpoint)
        );
        assert_eq!(
            parse_keep_bound("86400000", "field"),
            Ok(mesh::KeepBound::ForAgeMs(86_400_000))
        );

        let mut lane = distillery_lane();
        lane.promised_floor = "eventually".into();
        let refusal = lane.validate().expect_err("`eventually` is not a bound");
        assert!(refusal.contains("promised_floor"), "{refusal}");
        assert!(refusal.contains("eventually"), "{refusal}");
    }

    #[test]
    fn a_cadence_that_would_spin_or_never_run_is_refused() {
        for spoil in [
            (|lane: &mut DistilleryLaneSettings| lane.tick_every_ms = 0) as fn(&mut _),
            |lane: &mut DistilleryLaneSettings| lane.blob_gc_every_ms = 0,
            |lane: &mut DistilleryLaneSettings| lane.maintenance_every_ms = Some(0),
        ] {
            let mut lane = distillery_lane();
            spoil(&mut lane);
            assert!(lane.validate().is_err(), "{lane:?}");
        }
        let mut explicit_only = distillery_lane();
        explicit_only.maintenance_every_ms = None;
        assert_eq!(
            explicit_only.validate(),
            Ok(()),
            "`null` is a statement: maintenance stays an explicit command"
        );
    }

    #[test]
    fn a_trainer_lane_round_trips_and_is_absent_only_by_saying_so() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("trainer.json");
        let mut lane = distillery_lane();
        lane.trainer = Some(TrainerLaneSettings {
            device: "cpu".into(),
            library_root: None,
        });
        let settings = OwnerSettings {
            distillery: Some(lane.clone()),
            ..OwnerSettings::default()
        };
        settings.save(&path).unwrap();
        assert_eq!(OwnerSettings::load(&path).unwrap(), settings);
        assert_eq!(lane.validate(), Ok(()));

        let elsewhere = directory.path().join("elsewhere").join("library.redb");
        lane.trainer = Some(TrainerLaneSettings {
            device: "cpu".into(),
            library_root: Some(elsewhere.clone()),
        });
        let overridden = OwnerSettings {
            distillery: Some(lane),
            ..OwnerSettings::default()
        };
        let with_root = directory.path().join("override.json");
        overridden.save(&with_root).unwrap();
        assert_eq!(
            OwnerSettings::load(&with_root)
                .unwrap()
                .distillery
                .and_then(|lane| lane.trainer)
                .and_then(|trainer| trainer.library_root),
            Some(elsewhere)
        );
    }

    #[test]
    fn a_lane_that_never_mentions_a_nullable_field_is_refused_rather_than_assumed_off() {
        let directory = tempfile::tempdir().unwrap();
        for field in ["trainer", "maintenance_every_ms"] {
            let path = directory.path().join(format!("silent-{field}.json"));
            let mut json = serde_json::to_value(OwnerSettings {
                distillery: Some(distillery_lane()),
                ..OwnerSettings::default()
            })
            .unwrap();
            assert!(
                json["distillery"]
                    .as_object_mut()
                    .unwrap()
                    .remove(field)
                    .is_some(),
                "`{field}` is serialised, so removing it models an owner who never wrote it"
            );
            std::fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
            assert!(
                OwnerSettings::load(&path).is_err(),
                "forgetting to say and saying no must not look alike: an omitted \
                 `{field}` must fail loudly rather than default to off"
            );
        }
    }

    #[test]
    fn a_trainer_device_outside_the_closed_vocabulary_is_refused_by_name() {
        for device in ["wgpu", "cuda", "GPU", ""] {
            let mut lane = distillery_lane();
            lane.trainer = Some(TrainerLaneSettings {
                device: device.into(),
                library_root: None,
            });
            let refusal = lane
                .validate()
                .expect_err("the device vocabulary is exactly \"cpu\" and \"gpu\"");
            assert!(refusal.contains("distillery.trainer.device"), "{refusal}");
            assert!(
                refusal.contains(&format!("{device:?}")),
                "the refusal must name the value it refused: {refusal}"
            );
            assert!(
                refusal.contains("closed"),
                "the refusal must say why, not just that: {refusal}"
            );
        }

        for device in ["cpu", "gpu", "  gpu  "] {
            let mut lane = distillery_lane();
            lane.trainer = Some(TrainerLaneSettings {
                device: device.into(),
                library_root: None,
            });
            assert_eq!(
                lane.validate(),
                Ok(()),
                "{device:?} is inside the closed vocabulary"
            );
        }

        let mut lane = distillery_lane();
        lane.trainer = None;
        assert_eq!(
            lane.validate(),
            Ok(()),
            "`null` is a statement: this lane composes no trainer"
        );
    }

    #[test]
    fn hex_round_trips_and_rejects_the_wrong_length() {
        assert_eq!(parse_hex32(&hex32(&[0xab; 32])).unwrap(), [0xab; 32]);
        assert!(parse_hex32("abcd").is_err());
        assert!(parse_hex32(&"z".repeat(64)).is_err());
    }
}
