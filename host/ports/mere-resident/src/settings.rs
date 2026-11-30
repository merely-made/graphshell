// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Persisted owner settings for the Djinn resident.
//!
//! Durable configuration used to live only in the launcher's argument list,
//! which made every lasting choice (which graph, which lanes, which paired
//! devices) a property of a shell script rather than of the owner's profile.
//! Reinstalling the host, or editing the wrong wrapper, silently changed what
//! the device synchronised.
//!
//! Three boundaries hold here:
//!
//! - **Not in the credential vault.** Graphshell's storage lives under its own
//!   application directory. The Personae vault holds secrets and performs
//!   cryptographic operations; the two do not merge storage domains, even
//!   though the vault directory happened to be where the data root landed
//!   first. [`migrate_data_root`] moves that history forward.
//! - **One file per Personae profile.** A work face and a burner face do not
//!   share a paired-device roster or a set of enabled lanes, so cross-persona
//!   linkage stays opt-in.
//! - **Nothing secret.** Node ids and roster roots are public keys. Seeds,
//!   private keys, vault roots and decrypted slot payloads stay in Personae and
//!   never reach this file.

use std::path::{Path, PathBuf};

use mesh::KeepBound;
use muniment::atomic_file::write_bytes_with_backup;
use personae::ProfileId;
use serde::{Deserialize, Serialize};

mod commit;

pub use commit::LoadedSettings;

/// Djinn's own application directory.
///
/// Mirrors the platform choice personae makes for its vault, but deliberately
/// does not nest under it.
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
    // Preserve Graphshell's existing data root during the rename. The desktop
    // resident is a new owner name, not a migration that strands profiles.
    #[cfg(windows)]
    let name = "Graphshell";
    #[cfg(not(windows))]
    let name = "graphshell";
    base.join(name)
}

/// Where the personal-graph store and other Graphshell data belong.
pub fn default_data_root(app_dir: &Path) -> PathBuf {
    app_dir.join("data")
}

/// Where the data root used to live: inside the Personae vault directory,
/// beside `profiles/` and the wrapped auto-unlock root.
pub fn legacy_data_root(vault_dir: &Path) -> PathBuf {
    vault_dir.join("graphshell-data")
}

/// The settings file for one profile.
pub fn settings_path(app_dir: &Path, profile: &ProfileId) -> PathBuf {
    app_dir
        .join("settings")
        .join(format!("{}.json", sanitize_profile(&profile.0)))
}

/// A profile id reaches this process from an argument or an environment
/// variable and is about to become a filename, so it is constrained to
/// characters that cannot escape the settings directory.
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
    #[error("both {legacy} and {current} exist; refusing to guess which personal graph is current")]
    AmbiguousDataRoot { legacy: String, current: String },
}

/// Everything the resident host reads at start and may write back.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct OwnerSettings {
    /// External projections this profile permits applications to offer. Each
    /// entry grants a provider route and separately names its allowed viewers.
    /// Empty admits no providers. Loaded on restart; neither provider nor viewer
    /// labels grant custody privileges or prove executable identity.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub projection_providers: Vec<ProjectionProviderSettings>,
    /// What each declared application may receive: routes, custody calls and
    /// epoch contexts, by namespace. A connection gets only what its own
    /// declaration also names. There are no defaults: Djinn asks the owner
    /// the first time an application connects and writes a yes here
    /// (capability door D25). Loaded on restart; a yes applies at once.
    ///
    /// scope=profile; movement=local-only; mutability=restart-required;
    /// security=ordinary (names and namespaces, no key material).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applications: Option<Vec<ostiary::declaration::AppGrant>>,
    /// Applications the owner said no to. Djinn does not ask about them
    /// again until the owner removes them here.
    ///
    /// scope=profile; movement=local-only; mutability=restart-required;
    /// security=ordinary (names only).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub refused_applications: Vec<ostiary::app_admission::AppId>,
    /// Relays explicitly trusted for invited Graphshell co-op. Empty keeps
    /// co-op LAN-only. This profile-local choice takes effect on restart;
    /// invitation and graph authority remain separate from reachability.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub coop_relay_urls: Vec<String>,
    /// Absent means personal sync stays off for this profile.
    pub sync: Option<SyncSettings>,
    /// An application the resident keeps running while the vault is unlocked
    /// and ends on lock (cycle breaks P2 step 3). Absent means none.
    ///
    /// The key `knot` is read as this setting for one release: owner settings
    /// are on users' disks, and the old `knot` record named the persona,
    /// device label and evidence limits of the lane the resident used to
    /// compose. It is written back as `supervised`.
    #[serde(default, alias = "knot", skip_serializing_if = "Option::is_none")]
    pub supervised: Option<SupervisedAppSettings>,
    /// Absent means this device host does not compose the Distillery works.
    pub distillery: Option<DistilleryLaneSettings>,
    /// Absent means this device host does not compose the inference lane.
    /// Skipped when absent, so a file this build writes stays readable by a
    /// build that predates the lane.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inference: Option<InferenceLaneSettings>,
    /// The reservoir lane. Unlike the lanes above, absent means **on**: meres
    /// are reachable by default (Mark, 2026-09-23), and an owner turns the
    /// lane off here.
    #[serde(skip_serializing_if = "ReservoirLaneSettings::is_default")]
    pub reservoir: ReservoirLaneSettings,
    /// Physical content custody shared by every lane in this resident.
    #[serde(skip_serializing_if = "ResidentContentSettings::is_default")]
    pub content: ResidentContentSettings,
}

/// The owner's statement of which model the resident inference lane runs
/// (resident inference and recall plan, I1/I2).
///
/// The lane borrows the Distillery lane's model library (that plan's ruling
/// 3), so it is refused without a `distillery` block, and refused in a build
/// without the `inference` feature. The model may be the stub or a library row
/// binding a model manifest to its prompt-template artifact.
///
/// scope=profile; movement=local-only; mutability=restart-required;
/// security=ordinary (a model choice, no key material).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct InferenceLaneSettings {
    /// Optional guarded vector projection over retained sources. Requires the
    /// inference-embedding build feature; it never acquires a model or source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embedding: Option<distillery::inference_protocol::recall::EmbeddingRecallSettings>,
    /// Owner bounds for retained-source publications and prompt assembly.
    #[serde(default)]
    pub recall: distillery::inference_protocol::recall::RecallConfig,
    /// Which model answers.
    pub model: InferenceModelSettings,
}

/// Explicit local GPU weight-cache budgets. These are buffer capacity and
/// tensor payload bounds, not process RSS or total VRAM bounds. The owner must
/// leave room for shared weights, KV, a transient streamed layer and workspace.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct InferenceWeightCacheSettings {
    #[serde(default)]
    pub host_bytes: u64,
    #[serde(default)]
    pub device_layer_bytes: u64,
}

/// The models the inference lane can be told to run.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum InferenceModelSettings {
    /// esp's deterministic stub, which echoes the question: proves the lane
    /// and its route without a model.
    Stub,
    /// A content-addressed inference row in Distillery's model library.
    Library {
        /// Self-describing content reference of an `esp.inference-model/v1` row.
        row: String,
        /// Execution device. GPU requires the `inference-gpu` build feature.
        device: InferenceDeviceSettings,
        /// Maximum generated tokens per ask, stated by the owner.
        max_tokens: usize,
        /// Optional explicit GPU-only placement. Absent settings keep streaming.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        weight_cache: Option<InferenceWeightCacheSettings>,
    },
    /// Whole-model residence, discovered keyed stages, then local streaming.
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
    /// CPU execution: NdArray for legacy rows, Flex for explicit weight formats.
    Cpu,
    /// First discrete wgpu adapter, probed before device construction.
    Gpu,
}

/// The owner's statement of how the resident Distillery works runs on this
/// device.
///
/// **There is deliberately no `Default`**, mirroring
/// [`distillery::ResidentSettings`] and pandect's `MeshLendingSettings`: every
/// field here is something the owner said, not a plausible starting point. A
/// `Default` would let this lane start with cadences and a retention posture
/// nobody chose, and a retention posture nobody chose is exactly the thing a
/// governance revision is supposed to make impossible.
///
/// What is **not** here is as load-bearing as what is:
///
/// - **Device lending policy and stated conditions** live in pandect's
///   device-scoped `mesh_lending` block, because a lending posture belongs to
///   the machine rather than to a Personae profile. An enabled lane with no
///   such block is refused rather than defaulted.
/// - **The checkpoint authority** is not a setting. It is the derived mesh
///   author key of this profile — self-authority, because the single-device
///   ruling makes poster and runner one process. Typing a key here could only
///   ever hand retention governance to somebody else by accident.
/// - **The mesh id** is not a setting either; it is derived under
///   [`distillery::DISTILLERY_MESH_SALT`].
///
/// scope=profile; movement=local-only; mutability=restart-required;
/// security=ordinary (a revision tag and cadences, no key material).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DistilleryLaneSettings {
    /// How often the non-blocking mesh supervisor gets a turn.
    pub tick_every_ms: u64,
    /// How often an advanced frontier is checkpointed. `null` is a statement
    /// too: it leaves maintenance an explicit owner command. Omitting the
    /// field is refused, for the same reason [`trainer`](Self::trainer)
    /// refuses it: an owner who never said when their frontier is
    /// checkpointed has not said "never".
    #[serde(deserialize_with = "required_option")]
    pub maintenance_every_ms: Option<u64>,
    /// How often the physical store looks for content with no custody tag.
    pub blob_gc_every_ms: u64,
    /// Whether an accepted checkpoint may release this mesh's blob tags.
    pub collect_after_checkpoint: bool,
    /// The owner-bumped governance tag, exactly 64 hex characters.
    ///
    /// A checkpoint names the revision it was authored under, so bumping this
    /// is how an owner says "the rules changed" in a way peers can see. It is
    /// typed rather than derived precisely because only the owner knows when
    /// their intent changed.
    pub retention_revision: String,
    /// The hosting promise: `"forever"`, `"until-checkpoint"`, or a whole
    /// number of milliseconds.
    pub promised_floor: String,
    /// The erasure ceiling, in the same vocabulary as
    /// [`promised_floor`](Self::promised_floor).
    pub privacy_ceiling: String,
    /// Whether a checkpoint erases terminal job payloads.
    pub erase_terminal_at_checkpoint: bool,
    /// Clock disagreement tolerated when deciding whether a checkpoint would
    /// strand a lease.
    pub max_skew_ms: u64,
    /// Whether this lane composes Distillery's trainer resource, and on what.
    ///
    /// `null` is a statement, exactly as
    /// [`maintenance_every_ms`](Self::maintenance_every_ms) is: *this lane
    /// composes no trainer*. Omitting the field entirely is refused, because
    /// "I forgot to say" and "I said no" must not look alike when the answer
    /// decides whether a device advertises that it can train.
    #[serde(deserialize_with = "required_option")]
    pub trainer: Option<TrainerLaneSettings>,
}

impl DistilleryLaneSettings {
    /// Refuse a lane that could not be an honest owner statement: a cadence
    /// that would spin or that Tokio cannot run, a revision tag that is not a
    /// 32-byte key, or a retention bound outside the stated vocabulary.
    ///
    /// This is called at composition rather than at load, because
    /// [`OwnerSettings`] has no validation hook and inventing one here would
    /// change how every other section of that file behaves.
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
        Ok(())
    }

    /// The governance tag as the 32 bytes a [`mesh::PolicyRevision`] carries.
    pub fn retention_revision_bytes(&self) -> Result<[u8; 32], String> {
        parse_hex32(&self.retention_revision).map_err(|_| {
            format!(
                "distillery.retention_revision must be exactly 64 hex characters (got {:?})",
                self.retention_revision
            )
        })
    }
}

/// Deserialize an `Option` field that is genuinely required to be *written*.
///
/// Serde's derive quietly supplies `None` for a missing `Option` field, so a
/// field typed `Option<T>` normally cannot tell "the owner wrote null" from
/// "the owner never wrote it". Naming a `deserialize_with` removes that
/// implicit default — serde will not call a custom function for a field that
/// is not there — which is exactly the distinction every nullable field of
/// [`DistilleryLaneSettings`] needs: whether this device offers the ring a
/// trainer, or when it checkpoints its frontier, is not a question a typo may
/// answer. Both nullable fields there name this function, so the two cannot
/// drift apart again.
fn required_option<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(deserializer)
}

/// The owner's statement that this lane composes Distillery's trainer, and of
/// what it trains on and where the artifacts land.
///
/// **There is deliberately no `Default`**, for the same reason
/// [`DistilleryLaneSettings`] has none: a trainer is a thing a device offers
/// the ring, and nothing should acquire that offer by being left unwritten.
///
/// scope=profile; movement=local-only; mutability=restart-required;
/// security=ordinary (a device word and a path, no key material).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct TrainerLaneSettings {
    /// What the trainer runs on: `"cpu"` or `"gpu"`.
    ///
    /// `"gpu"` means *this machine's discrete GPU*, and it is answerable only
    /// by a build carrying djinn's `trainer-gpu` feature. Saying it on a build
    /// without that feature refuses composition by name; saying it on a
    /// machine whose wgpu runtime would not bind a real discrete adapter
    /// refuses too, naming what was found instead.
    pub device: String,
    /// Override the model library's location. `null` means the derived
    /// persona-scoped path under the data root, which is what it should
    /// normally be.
    pub library_root: Option<PathBuf>,
}

impl TrainerLaneSettings {
    /// Refuse a device word this lane has no meaning for.
    ///
    /// The vocabulary is closed and two words wide, and this check is
    /// deliberately *syntactic*. A settings file is validated on whatever
    /// machine happens to read it, so refusing `"gpu"` here would make the
    /// same file valid or invalid depending on what was plugged in. The two
    /// real questions — does this build carry the `trainer-gpu` feature, and
    /// would the wgpu runtime actually bind a discrete adapter on this machine
    /// — are answered at composition by
    /// [`crate::resident_distillery`], which refuses by name in both
    /// directions rather than falling back to the CPU nobody asked for.
    ///
    /// Anything outside the two words is still refused right here, naming what
    /// it refused, because a typo must never become a device.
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

/// Read one retention bound out of the owner's closed vocabulary.
///
/// Shared by [`DistilleryLaneSettings::validate`] and the lane's conversion
/// into [`mesh::MeshRetentionPolicy`], so a string that validates is exactly a
/// string that converts.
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

/// Owner-configurable backing for resident content-addressed bytes.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ResidentContentSettings {
    /// Explicit wallet namespace for Turnstone retained-content custody.
    /// Absent disables this operation; no wallet or epoch is created implicitly.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retained_persona: Option<personae::PersonaId>,
    /// Override the physical iroh store root. Normally left unset.
    pub root: Option<PathBuf>,
    /// How often unleased bytes are considered for collection.
    pub gc_interval_seconds: u64,
    /// Maximum ciphertext bytes kept after fetching domain media on this device.
    /// A zero budget allows an open without keeping a copy. Origin bodies are pinned separately.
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

/// The owner's reservoir lane: every mere of one wallet persona, held by this
/// resident under the shared root (reservoir plan, V1).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ReservoirLaneSettings {
    /// False turns the lane off.
    pub enabled: bool,
    /// The wallet persona whose reservoir this resident holds. Unset means the
    /// sole persona in the wallet's index, which custody discloses.
    pub persona: Option<personae::PersonaId>,
    /// Device-local installed custodian client files for independently unlocked domains.
    /// A new registered mere records the custodian's public identity at enrollment.
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub domain_vaults: std::collections::BTreeMap<String, PathBuf>,
    /// Opt enrolled products into a fresh signed log. Existing journals are retained.
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub causal_domains: std::collections::BTreeSet<String>,
    /// Offer web-address handoff to the receiving device's default browser.
    /// Profile-local, opt-in and read at resident startup; no executable paths.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub open_web_addresses: bool,
    /// Carry standalone Graphshell focus and layout into Turnstone on first
    /// live session open. Profile-local, opt-in and read at resident startup.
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

/// An application the resident supervises: started when the vault is
/// unlocked and the door is up, ended on lock, restarted on unlock.
///
/// The resident names no application's crate. It starts `command` with the
/// door's endpoint in `GRAPHSHELL_APP_ENDPOINT`; the application connects as
/// itself, declares what it needs, and holds only what the owner grants
/// (custody, `blob-custody-v1`). `{data_root}` and `{endpoint}` in `command`
/// and `args` are replaced with the resident's data root and door endpoint.
///
/// scope=profile; movement=local-only; mutability=restart-required;
/// security=ordinary (a command line, no key material).
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct SupervisedAppSettings {
    /// The application's id at the door, for events and logs.
    pub app: String,
    /// The executable: a path, or a name found on `PATH`.
    pub command: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
}

/// What `deny_unknown_fields` accepts: the current record or the one release's
/// legacy `knot` record.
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

/// The pre-P2 `knot` owner setting, read for one release.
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
    /// Names the personal graph. Both devices must use the same name: it is
    /// hashed with a domain separator into the graph id.
    pub graph: String,
    /// Overrides the store location. Normally left unset.
    pub store_path: Option<PathBuf>,
    /// Additional 64-hex public roster roots. The local Personae root joins
    /// automatically and does not need listing.
    pub roster_roots: Vec<String>,
    pub paired_devices: Vec<PairedDevice>,
    pub lanes: LaneSettings,
    /// Seal this graph's operations, so a device outside its key group cannot
    /// read them even holding the bytes.
    ///
    /// **Turn this on for one device.** Settings are per device and are not
    /// synced, so this is naturally where it lands. The device that turns it
    /// on creates the key group and admits the others as their pre-keys
    /// arrive; the others need nothing set. Two devices creating independently
    /// would produce two groups on one graph, each unable to read the other,
    /// so a device that can already see a group on the lane waits to be added
    /// rather than starting a second one.
    ///
    /// **What this actually controls is creating the group, not sealing.**
    /// Once a graph has a key group and this device is in it, this device
    /// seals what it writes whether or not this flag is set here, and that is
    /// deliberate: a keyed device that kept writing in the clear would leave
    /// the graph half sealed, which is the same as not sealed at all.
    ///
    /// So turning it off later stops nothing. It does not unseal what is
    /// stored, does not surrender this device's key, and does not stop it
    /// sealing. Removing a device from the group is what unpairing does.
    #[serde(default)]
    pub encrypted: bool,
    /// iroh relay urls to register.
    ///
    /// Empty means this device is LAN-only: p2panda registers no relay by
    /// default, and without one a peer is reachable only at a directly
    /// routable address the other side already knows, which mDNS supplies on a
    /// shared link and nothing supplies off one.
    ///
    /// A relay sees which devices talk to each other and when, even though it
    /// cannot read the contents, so which relay to trust is the owner's
    /// decision. That is why this is a setting with no default rather than a
    /// public relay wired in.
    pub relay_urls: Vec<String>,
}

/// A device this profile syncs with.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct PairedDevice {
    /// Reachability: the peer's 64-hex per-graph transport node id.
    ///
    /// Deliberately not a ticket. A ticket carries the peer's address as of its
    /// last bind and goes stale when that device restarts; a node id is derived
    /// from the peer's master seed and the graph salt, so it keeps working.
    /// The identity lives here; [`last_endpoint`](Self::last_endpoint) is only
    /// ever a disposable hint about where that identity was last seen.
    pub node_id: String,
    /// Authority: the peer's 64-hex Personae master public root.
    ///
    /// Reachability and authority are separate facts and a node id cannot
    /// carry both. The roster is what admits a writer, so a device recorded
    /// without a root can still receive this graph while its own operations
    /// are refused as `WriterNotAdmitted`.
    ///
    /// That is a real configuration, a device that reads without
    /// contributing, so it stays representable. It is reported at start-up so
    /// it cannot become a silent accident.
    #[serde(default)]
    pub root: Option<String>,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub added_ms: u64,
    /// The identity of THIS pairing, as opposed to the device: minted when the
    /// pair is recorded, retired by unpair, minted fresh by re-pair. The
    /// transfer grant binds to it (H6 addendum) precisely so unpair-then-repair
    /// cannot revive old queued transfers; a `node_id` revives across re-pair
    /// and `added_ms` is a clock, so neither can carry that meaning. `None` on
    /// records written before 2026-08-03.
    #[serde(default)]
    pub pairing_id: Option<String>,
    /// The peer's last known endpoint ticket: a relay-tagged address set as of
    /// the last time this device actually talked to it. The cached-address
    /// rung of the resolver ladder, and the reason a device whose mDNS is dead
    /// can still redial a sibling after both ends restart.
    ///
    /// A hint, never identity: it is seeded into the transport best-effort at
    /// open (a stale or garbled value is logged and skipped, not fatal) and
    /// refreshed while the peer is connected. Stale costs a failed dial
    /// candidate, not a wrong belief.
    #[serde(default)]
    pub last_endpoint: Option<String>,
    /// Readability: this device's group pre-key bundle, hex encoded, as
    /// disclosed with its pairing facts.
    ///
    /// Recorded only for a device that cannot announce itself, which is one
    /// with no [`root`](Self::root): it authors nothing, so nothing it says
    /// reaches the lane. A device that can author publishes its own and this
    /// stays `None`.
    ///
    /// Held rather than published once and forgotten, because the lane may not
    /// have been reachable at the moment of pairing and the relay has to be
    /// able to try again.
    #[serde(default)]
    pub prekey: Option<String>,
}

/// Which lanes leave this device.
///
/// The structural graph lane is always present once sync is on. Every lane
/// here is off until the owner turns it on; `access_records` in particular
/// carries chronology, including the addresses actually used.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct LaneSettings {
    pub facets: Vec<String>,
    pub access_records: bool,
    pub saved_scenes: bool,
    /// scope=persona; movement=persona-synced opt-in; mutability=live;
    /// security=ordinary. Handler preferences are public ids, never secret
    /// material.
    pub handler_preferences: bool,
    pub blob_availability: bool,
}

/// Owner policy for one app-owned projection route. Limits are explicit in
/// persisted settings; the host validates their bounds before serving.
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
    /// The grants declared applications are admitted under: the owner's, and
    /// the resident's own command line.
    pub fn application_grants(
        &self,
    ) -> Result<Vec<ostiary::declaration::AppGrant>, crate::applications::ApplicationPolicyError> {
        let mut grants = self.applications.clone().unwrap_or_default();
        grants.push(crate::applications::resident_grant());
        crate::applications::validated(grants)
    }

    pub fn coop_relays(
        &self,
    ) -> Result<Vec<transport::p2panda_transport::RelayUrl>, transport::TransportError> {
        transport::P2pandaHostPolicy::parse_relay_urls(
            self.coop_relay_urls.iter().map(String::as_str),
        )
    }

    /// Read the settings for a profile. A missing file is not an error: it
    /// means this profile has no stored preferences yet. Malformed content is
    /// an error, because silently falling back to defaults would quietly turn
    /// lanes off or drop paired devices.
    pub fn load(path: &Path) -> Result<Self, OwnerSettingsError> {
        Self::load_for_commit(path).map(|loaded| loaded.settings)
    }

    /// Write settings through the shared recoverable replacement path. A
    /// mid-write failure leaves the previous file intact; interruption during
    /// its two-rename fallback can leave the old file in `.previous`.
    ///
    /// This does not notice a write made since the settings were loaded. A
    /// caller that edits a file other processes also write uses
    /// [`OwnerSettings::update`] instead.
    pub fn save(&self, path: &Path) -> Result<(), OwnerSettingsError> {
        let document = self.document(path)?;
        write_bytes_with_backup(path, &document).map_err(|error| OwnerSettingsError::File {
            path: path.display().to_string(),
            message: error.to_string(),
        })
    }

    /// The bytes `save` and `commit` write.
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
    /// Every root admitted to write this graph: the standalone roots plus the
    /// root recorded against each paired device.
    ///
    /// Pairing records both facts together so that one unpair removes both. A
    /// root left behind after its device was dropped would be write authority
    /// the owner believes they revoked.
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

    /// Paired devices with no roster root. They receive this graph; their own
    /// writes are refused.
    pub fn receive_only_devices(&self) -> Vec<&PairedDevice> {
        self.paired_devices
            .iter()
            .filter(|device| device.root.is_none())
            .collect()
    }

    /// The paired devices' node ids as raw keys.
    pub fn paired_node_keys(&self) -> Result<Vec<[u8; 32]>, OwnerSettingsError> {
        self.paired_devices
            .iter()
            .map(|device| parse_hex32(&device.node_id))
            .collect()
    }

    /// Record a paired device, with its write authority when known. Returns
    /// false when that node id was already present, so re-pairing does not
    /// accumulate duplicates.
    pub fn pair(
        &mut self,
        node_id: [u8; 32],
        root: Option<[u8; 32]>,
        label: &str,
        at_ms: u64,
    ) -> bool {
        self.pair_with_prekey(node_id, root, label, at_ms, None)
    }

    /// Record a pairing along with a pre-key its device cannot publish itself.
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

    /// Record where a paired device was last actually reached. Returns whether
    /// anything changed, so the caller saves only when there is something new
    /// to save.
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

    /// Forget a paired device. Returns false when it was not paired, so
    /// unpairing twice is not an error.
    pub fn unpair(&mut self, node_id: [u8; 32]) -> bool {
        let node_id = hex32(&node_id);
        let before = self.paired_devices.len();
        self.paired_devices
            .retain(|device| !device.node_id.eq_ignore_ascii_case(&node_id));
        self.paired_devices.len() != before
    }
}

/// Command-line overrides for the sync section.
///
/// Peer tickets are absent on purpose. A ticket is only good until the peer
/// rebinds, so storing one would rebuild the staleness the node-id roster
/// exists to avoid; tickets stay a command-line bootstrap for the across-network
/// case that mDNS cannot serve.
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
    /// Whether any override was supplied at all.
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
    /// Fold command-line overrides over the stored settings.
    ///
    /// A supplied value wins. A lane flag can only turn a lane on, because the
    /// flags have no negative form; to turn a lane off, edit the file. Lists
    /// replace rather than merge, so an explicit run is exactly reproducible
    /// from its own arguments.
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
                // --sync-peer-node carries reachability only, so an override
                // pairs receive-only; write authority comes from --sync-root
                // or the stored roster.
                .map(|node_id| PairedDevice {
                    node_id,
                    root: None,
                    label: String::new(),
                    added_ms: 0,
                    // A one-off argument is not a recorded pairing: nothing
                    // should bind to it, and it has no history to hint from.
                    pairing_id: None,
                    last_endpoint: None,
                    // Receive-only, and nothing supplied one: an
                    // override that authors nothing has no prekey to
                    // hold, matching what `pair` itself records.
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

/// Decide the sync configuration in force for this run.
///
/// Sync is on when either the file configures it or an argument asks for it.
/// `None` means the owner has not enabled it for this profile.
pub fn resolve_sync(
    stored: Option<SyncSettings>,
    overrides: SyncOverrides,
) -> Option<SyncSettings> {
    match (stored, overrides.is_empty()) {
        (None, true) => None,
        (stored, _) => {
            let resolved = stored.unwrap_or_default().with_overrides(overrides);
            // A graph name is what identifies the shared graph; without one
            // there is nothing to join.
            if resolved.graph.trim().is_empty() {
                None
            } else {
                Some(resolved)
            }
        },
    }
}

/// Move the data root out of the Personae vault, once.
///
/// Returns the path actually in force. A failed move is an error rather than a
/// silent fresh start: the store holds the personal graph, and beginning again
/// with an empty one would look exactly like data loss.
pub fn migrate_data_root(
    legacy: &Path,
    current: &Path,
) -> Result<DataRootMigration, OwnerSettingsError> {
    if !legacy.exists() {
        return Ok(DataRootMigration::NothingToDo);
    }
    if current.exists() {
        return Err(OwnerSettingsError::AmbiguousDataRoot {
            legacy: legacy.display().to_string(),
            current: current.display().to_string(),
        });
    }
    if let Some(parent) = current.parent() {
        std::fs::create_dir_all(parent).map_err(|error| OwnerSettingsError::File {
            path: parent.display().to_string(),
            message: error.to_string(),
        })?;
    }
    std::fs::rename(legacy, current).map_err(|error| OwnerSettingsError::File {
        path: legacy.display().to_string(),
        message: format!("move to {}: {error}", current.display()),
    })?;
    Ok(DataRootMigration::Moved {
        from: legacy.to_path_buf(),
        to: current.to_path_buf(),
    })
}

#[derive(Debug, PartialEq, Eq)]
pub enum DataRootMigration {
    NothingToDo,
    Moved { from: PathBuf, to: PathBuf },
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

/// Decode hex of any length, for values that are not fixed-width keys.
///
/// A relayed pre-key bundle is the case: it is a whole encoded structure
/// rather than a 32-byte identifier, so `parse_hex32` cannot read it. Empty
/// input is refused rather than decoding to nothing, because a pre-key nobody
/// typed and one somebody typed wrongly should not look the same.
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
        // Written back in the new shape, which reads as itself.
        let written = serde_json::to_string(&legacy).unwrap();
        assert!(written.contains("\"supervised\"") && !written.contains("\"knot\""), "{written}");
        let again: OwnerSettings = serde_json::from_str(&written).unwrap();
        assert_eq!(again.supervised, legacy.supervised);
        // An unknown field in either shape is still refused.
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
            projection_providers: Vec::new(),
            applications: None,
            refused_applications: Vec::new(),
            coop_relay_urls: Vec::new(),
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
            content: ResidentContentSettings::default(),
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
        // Unpair then re-pair the same node. The device is the same; the
        // PAIRING is not, and a grant bound to the old id must not revive.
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
        // A settings file from before 2026-08-03: no pairing_id, no
        // last_endpoint. deny_unknown_fields cuts the other way (new file, old
        // binary), so this direction has to be explicit about defaulting.
        let json = r#"{"sync":{"graph":"personal","paired_devices":[
            {"node_id":"aa","root":null,"label":"old","added_ms":5}]}}"#;
        let parsed: OwnerSettings = serde_json::from_str(json).unwrap();
        let device = &parsed.sync.as_ref().unwrap().paired_devices[0];
        assert_eq!(device.pairing_id, None);
        assert_eq!(device.last_endpoint, None);
    }

    #[test]
    fn the_reservoir_lane_is_on_unless_the_owner_turns_it_off() {
        // Unlike every other lane, absence means on (Mark, 2026-09-23).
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
    fn the_data_root_moves_once_and_refuses_to_guess_when_both_exist() {
        let directory = tempfile::tempdir().unwrap();
        let legacy = directory.path().join("vault").join("graphshell-data");
        let current = directory.path().join("Graphshell").join("data");
        assert_eq!(
            migrate_data_root(&legacy, &current).unwrap(),
            DataRootMigration::NothingToDo
        );

        std::fs::create_dir_all(legacy.join("personal-sync")).unwrap();
        std::fs::write(legacy.join("personal-sync").join("graph.redb"), b"store").unwrap();
        let moved = migrate_data_root(&legacy, &current).unwrap();
        assert!(matches!(moved, DataRootMigration::Moved { .. }));
        assert!(current.join("personal-sync").join("graph.redb").exists());
        assert!(!legacy.exists());

        std::fs::create_dir_all(&legacy).unwrap();
        assert!(
            migrate_data_root(&legacy, &current).is_err(),
            "two candidate stores must stop the host rather than have it pick \
             one and appear to lose the other"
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

        // An override path is the owner's word about where artifacts live, so
        // it round-trips as itself rather than being normalised away.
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

        // Both real words pass *here*, and that is the whole point of the
        // split: whether this build and this machine can honour `"gpu"` is a
        // composition question, and answering it in a settings validator would
        // make the same file valid on one desktop and invalid on the next.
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
