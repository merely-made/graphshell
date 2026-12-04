// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Per-pane view-intent sidecar — durable storage for view-local
//! state that doesn't belong in graph truth.
//!
//! v0 carries only the per-orrery `hidden_relations` set so a user's
//! hide gestures survive restarts. Per the
//! [`ViewIntent` sidecar plan](../../../../design_docs/mere_docs/implementation_strategy/2026-05-14_view_intent_sidecar_plan.md)
//! and the [framing brief §5.3](../../../../design_docs/mere_docs/research/2026-05-11_browser_multiplexer_framing.md#53-view-intent-persistence-viewintent-sidecar):
//!
//! ```text
//! <sessions_dir>/
//! └── <session_id>/
//!     ├── manifest.json            ← ManifestStore
//!     ├── graph.json               ← GraphSession
//!     └── views/
//!         └── <frame_id>/
//!             └── <pane_id>.json   ← this module
//! ```
//!
//! v0a (this module) is the I/O primitive: type definitions plus
//! `save_view_intent` / `load_view_intent` / `view_intent_exists`.
//! v0b host wiring (load on pane bootstrap, save on `HideRelation`
//! toggle) lands in `host` as a follow-up; see the plan's §4 for
//! the open questions around session-id resolution at pane scope.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::curation::FoldRecord;
use sceno::LinkKey;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Subdirectory under the session root holding per-frame /
/// per-pane view sidecars.
pub const VIEW_INTENT_DIR: &str = "views";

/// The schema a [`ViewIntent`] carries when a session stores it as an opaque
/// view state: arrangement only (engine split D133, contract C7). Attention
/// stays in the device-local [`AttentionState`].
pub const VIEW_INTENT_SCHEMA: &str = "mere.view-intent/v2";

/// A hidden relation named by the engine's ordinal tag, as written before L7.
pub const RELATION_ORDINAL_TAG: &str = "a hidden relation by ordinal tag, before L7";

/// The schema view states carried before C7, when a view also held camera,
/// focus and mirror mode. Pandect reads entries written before the schema
/// tag as this one. A value of it decodes as a [`ViewIntent`]: the attention
/// keys are dropped.
pub const VIEW_INTENT_SCHEMA_V1: &str = "mere.view-intent/v1";

/// One entry in [`ViewIntent::hidden_relations`], keyed by stable node UUIDs
/// and the hidden relation's IRI (declared-lens D19): its predicate's, or for
/// traversal and open predicates its family's, so a Hyperlink line and a
/// Cites line on the same node pair persist independently. A record written
/// before L7 holds the engine's ordinal `relation_tag` instead; it is refused
/// by name ([`RELATION_ORDINAL_TAG`], long-runs D88). The IRI is stored by its
/// UUIDv5, and as text too off the core pack (D28), as
/// `{"uuid": .., "iri": ..}`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub struct HiddenRelationRecord {
    pub from_id: Uuid,
    pub to_id: Uuid,
    #[serde(serialize_with = "mere::model::relation::stored::nested::serialize")]
    pub relation: String,
}

impl HiddenRelationRecord {
    pub fn new(from_id: Uuid, to_id: Uuid, relation: impl Into<String>) -> Self {
        Self {
            from_id,
            to_id,
            relation: relation.into(),
        }
    }
}

impl<'de> Deserialize<'de> for HiddenRelationRecord {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Fields {
            from_id: Uuid,
            to_id: Uuid,
            #[serde(
                default,
                deserialize_with = "mere::model::relation::stored::nested::option::deserialize"
            )]
            relation: Option<String>,
            #[serde(default)]
            relation_tag: Option<u32>,
        }
        let fields = Fields::deserialize(deserializer)?;
        let relation = match (fields.relation, fields.relation_tag) {
            (Some(relation), _) => relation,
            (None, Some(_)) => return Err(mere::model::old_form::refuse(RELATION_ORDINAL_TAG)),
            (None, None) => return Err(serde::de::Error::missing_field("relation")),
        };
        Ok(Self::new(fields.from_id, fields.to_id, relation))
    }
}

/// Persistable per-pane arrangement: what a person deliberately sets up for
/// a view (hidden relations, links and assertions, folds, layout strategy, the
/// command menu). It replicates through the view log. Camera, focus and mirror
/// mode are attention, which stays on the device ([`AttentionState`], engine
/// split D133, contract C7); a value stored before that, schema
/// [`VIEW_INTENT_SCHEMA_V1`], decodes here with those keys dropped.
///
/// `BTreeSet` over `HashSet` for deterministic JSON output —
/// dev-tier inspection wants stable diffs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ViewIntent {
    #[serde(default)]
    pub hidden_relations: BTreeSet<HiddenRelationRecord>,
    /// Hidden logical links keyed by their stable unordered endpoint pair
    /// and source stratum. This is distinct from `hidden_relations`, which
    /// retains the older directed per-kind/cell visibility semantics.
    #[serde(default)]
    pub hidden_links: BTreeSet<LinkKey>,
    /// Hidden exact relation assertions by their stable source assertion ID.
    /// This composes with whole-link hides and legacy selector hides without
    /// widening either to a broader target.
    #[serde(default)]
    pub hidden_assertions: BTreeSet<String>,
    /// The view's folds (mer3ly site plan, Rulings 163 to 165): several,
    /// never sharing a member. Their members remain source graph members; a
    /// record only tells a projection to draw them as one stand-in. A saved
    /// version 1 record is refused by name (long-runs D88).
    #[serde(default)]
    pub folds: Vec<FoldRecord>,
    /// Fold records this host could not apply (another scope, a newer
    /// version, a member since gone), kept as written so a host that can
    /// apply them finds them intact after this one saves.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained_folds: Vec<serde_json::Value>,
    /// The orrery pane's active layout strategy (a cartography adapter `projection_id`,
    /// e.g. `"phyllotaxis.default"`), or `None` for force-directed (seiche, the default).
    /// The host re-applies it on load; the positions themselves are recomputed, never
    /// persisted (analytic layouts re-derive from the node set). (Layout picker.)
    #[serde(default)]
    pub strategy: Option<String>,
    /// A host's command menu as the person keeps it (Scenograph editor plan,
    /// SE31; moved from `command-menu` to Hest at H1). `None` for views that
    /// are not a menu; absent from older views.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commands: Option<hest::menu::CommandChoices>,
}

impl ViewIntent {
    pub fn new() -> Self {
        Self::default()
    }

    /// True when nothing in this `ViewIntent` is worth persisting.
    /// The save path can skip the file for the empty case; the load
    /// path returns `Ok(None)` and the host falls back to default.
    pub fn is_empty(&self) -> bool {
        self.hidden_relations.is_empty()
            && self.hidden_links.is_empty()
            && self.hidden_assertions.is_empty()
            && self.folds.is_empty()
            && self.retained_folds.is_empty()
            && self.strategy.is_none()
            && self.commands.is_none()
    }
}

/// Filename for one pane's view-intent sidecar. The pane-id portion
/// is rendered as the decimal `PaneId(u64)`; the host computes the
/// containing frame directory.
pub fn pane_intent_filename(pane_id: u64) -> String {
    format!("{pane_id}.json")
}

/// Build the path `<session_dir>/views/<frame_id>/<pane_id>.json`.
/// `session_dir` is the per-session root (sibling to `manifest.json`
/// and `graph.json`). `frame_id_str` should be the `FrameId`'s
/// underlying UUID string (lowercase, hyphenated). Constructing the
/// path is pure — callers can use it for existence checks before
/// loading.
pub fn view_intent_path(session_dir: &Path, frame_id_str: &str, pane_id: u64) -> PathBuf {
    session_dir
        .join(VIEW_INTENT_DIR)
        .join(frame_id_str)
        .join(pane_intent_filename(pane_id))
}

/// Serialise `intent` to JSON and replace it through the shared recoverable writer
/// to the sidecar path. Creates intermediate directories as needed
/// — sessions don't usually start with a `views/` folder.
///
/// Returns `Ok(())` even when `intent.is_empty()`; callers that want
/// to skip empty writes should check via [`ViewIntent::is_empty`]
/// before calling. Saving the empty document is harmless but creates
/// a file the loader will faithfully restore as the default value.
pub fn save_view_intent(
    session_dir: &Path,
    frame_id_str: &str,
    pane_id: u64,
    intent: &ViewIntent,
) -> io::Result<()> {
    let target = view_intent_path(session_dir, frame_id_str, pane_id);
    let json = serde_json::to_string_pretty(intent)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    muniment::atomic_file::write_bytes_with_backup(&target, json.as_bytes())
}

/// Read `<session_dir>/views/<frame_id>/<pane_id>.json` and parse it
/// as `ViewIntent`. Returns `Ok(None)` when the file doesn't exist
/// (fresh pane — the host falls back to `ViewIntent::default()`). A file
/// in an old form is refused by name and left as it is.
pub fn load_view_intent(
    session_dir: &Path,
    frame_id_str: &str,
    pane_id: u64,
) -> io::Result<Option<ViewIntent>> {
    let path = view_intent_path(session_dir, frame_id_str, pane_id);
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path)?;
    let intent: ViewIntent = serde_json::from_str(&text).map_err(|error| {
        let text = error.to_string();
        match mere::model::old_form::form_in(&text) {
            Some(form) => io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "{} is {}; it is left as it is",
                    path.display(),
                    mere::model::old_form::message(form)
                ),
            ),
            None => io::Error::new(io::ErrorKind::InvalidData, error),
        }
    })?;
    Ok(Some(intent))
}

/// True when the sidecar exists for this pane. Helper for callers
/// that want to skip the read when nothing's there to load.
pub fn view_intent_exists(session_dir: &Path, frame_id_str: &str, pane_id: u64) -> bool {
    view_intent_path(session_dir, frame_id_str, pane_id).exists()
}

mod attention;
pub use attention::{AttentionState, CameraSnapshot};

#[cfg(test)]
mod tests;
