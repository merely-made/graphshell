use chirograph::{AdvertisedAction, IntentEffect, IntentReference};
use kernel::graph::{CapturedDelta, Graph, NodeFacetStore};
use kernel::persistence::GraphSnapshot;
use incipit::view::ViewIntent;
use pandect::SessionId;
use scenotime::{Revision, SceneEpoch};
use serde::{Deserialize, Serialize};

#[cfg(feature = "view")]
pub(crate) fn session_media(
    card: &chirograph::PortableCardV1,
) -> Result<chirograph::ContentHash, String> {
    if card.media.len() != 1 {
        return Err("The explicit session must disclose its scoped graph material with exactly one media resource.".into());
    }
    Ok(card.media[0])
}

pub const SESSION_GRAPH_SCHEMA: &str = "mere.session.graph/v1";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionGraphV1 {
    pub schema: String,
    pub application: String,
    pub views: std::collections::BTreeMap<String, ViewIntent>,
    #[serde(default)]
    pub attention: std::collections::BTreeMap<String, incipit::view::AttentionState>,
    pub session: SessionId,
    pub read_only: bool,
    pub epoch: SceneEpoch,
    pub revision: Revision,
    pub graph: GraphSnapshot,
    pub facets: NodeFacetStore,
}

impl SessionGraphV1 {
    pub fn into_graph(self) -> Result<Graph, String> {
        if self.schema != SESSION_GRAPH_SCHEMA {
            return Err(format!("unknown session graph schema {:?}", self.schema));
        }
        let mut graph = Graph::try_from_snapshot(&self.graph).map_err(|error| error.to_string())?;
        graph
            .install_facets(self.facets)
            .map_err(|error| error.to_string())?;
        Ok(graph)
    }
}

pub const MERE_SESSIONS: &str = "djinn.mere/v1/sessions";
pub const MERE_GRAPH: &str = "djinn.mere/v1/graph";
pub const SESSIONS_SOURCE: &str = "mere.sessions";
pub const MERE_ID_LABEL: &str = "Mere ID";
pub const LINE_LABEL: &str = "Line";
pub const HEAD_LABEL: &str = "Head";
pub const FORK_BADGE: &str = "Fork";
pub const TRASHED_BADGE: &str = "Trashed";
pub const MINT_SESSION_INTENT: &str = "mere.sessions.mint";
pub const ATTACH_SESSION_INTENT: &str = "mere.sessions.attach";
pub const FORK_SESSION_INTENT: &str = "mere.sessions.fork";
pub const BRANCH_SESSION_INTENT: &str = "mere.sessions.branch";
pub const MERGE_SESSION_INTENT: &str = "mere.sessions.merge";
pub const TRASH_SESSION_INTENT: &str = "mere.sessions.trash";
pub const RESTORE_SESSION_INTENT: &str = "mere.sessions.restore";
pub const SESSIONS_SCHEMA: &str = "mere.sessions/v1";

pub const MERGE_SOURCE: &str = "mere.merge";
pub const RESOLVE_MERGE_INTENT: &str = "mere.merge.resolve";
pub const CANCEL_MERGE_INTENT: &str = "mere.merge.cancel";
pub const MERGE_SCHEMA: &str = "mere.merge/v1";
pub const PENDING_MERGE_SCHEMA: &str = "mere.merge.pending/v1";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingMergeV1 {
    pub schema: String,
    pub source: SessionId,
    pub source_name: String,
    pub target: SessionId,
    pub target_name: String,
    pub conflicts: Vec<crate::MergeConflict>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub carried: Vec<MergeChoiceV1>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dropped: Vec<crate::DroppedChoice>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MergeChoiceV1 {
    pub part: kernel::graph::Part,
    pub choice: pandect::MergeChoice,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MergeResolutionV1 {
    pub schema: String,
    pub source: SessionId,
    #[serde(default)]
    pub choices: Vec<MergeChoiceV1>,
}

impl MergeResolutionV1 {
    pub fn new(source: SessionId, choices: Vec<MergeChoiceV1>) -> Self {
        Self {
            schema: MERGE_SCHEMA.to_string(),
            source,
            choices,
        }
    }
}

pub const MERE_ARCHIVE: &str = "djinn.mere/v1/archive";
pub const ARCHIVE_SOURCE: &str = "mere.archive";
pub const SAVE_CODICIL_INTENT: &str = "mere.archive.save";
pub const OPEN_CODICIL_INTENT: &str = "mere.archive.open";
pub const COMPOSE_CODICILS_INTENT: &str = "mere.archive.compose";
pub const ARCHIVE_SCHEMA: &str = "mere.archive/v1";
pub const ARCHIVE_SESSION_LABEL: &str = "Session";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchiveActionV1 {
    pub schema: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionId>,
    #[serde(default)]
    pub codicils: Vec<String>,
}

impl ArchiveActionV1 {
    pub fn save(session: SessionId) -> Self {
        Self {
            schema: ARCHIVE_SCHEMA.into(),
            session: Some(session),
            codicils: Vec::new(),
        }
    }
    pub fn on(codicils: Vec<String>) -> Self {
        Self {
            schema: ARCHIVE_SCHEMA.into(),
            session: None,
            codicils,
        }
    }
}

pub fn archive_action(intent: &str, label: &str) -> AdvertisedAction {
    advertised(
        intent,
        label,
        "Keep an immutable archive, browse a thaw, or compose source codicils.",
        ARCHIVE_SCHEMA,
        IntentEffect::DomainTruth,
    )
}

pub const SESSION_ITEM_SOURCE: &str = "mere.session";

pub const APPLY_EDITS_INTENT: &str = "mere.session.apply";
pub const RESOLVE_HEADS_INTENT: &str = "mere.session.resolve-heads";
pub const APPLY_EDITS_SCHEMA: &str = "mere.session.apply/v1";
pub const UNDO_INTENT: &str = "mere.session.undo";
pub const REDO_INTENT: &str = "mere.session.redo";
pub const STEP_SCHEMA: &str = "mere.session.step/v1";
pub const SET_VIEW_INTENT: &str = "mere.session.view";
pub const SET_VIEW_SCHEMA: &str = "mere.session.view/v1";

pub mod domain_media;
pub mod graph_change;
mod attention;
pub use attention::{SET_ATTENTION_INTENT, SET_ATTENTION_SCHEMA, SetAttentionV1};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplyEditsV1 {
    pub schema: String,
    pub edits: Vec<CapturedDelta>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<Revision>,
}

impl ApplyEditsV1 {
    pub fn new(edits: Vec<CapturedDelta>) -> Self {
        Self {
            schema: APPLY_EDITS_SCHEMA.to_string(),
            edits,
            expected_revision: None,
        }
    }

    pub fn checked(revision: Revision, edits: Vec<CapturedDelta>) -> Self {
        Self {
            expected_revision: Some(revision),
            ..Self::new(edits)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepV1 {
    pub schema: String,
}

impl Default for StepV1 {
    fn default() -> Self {
        Self {
            schema: STEP_SCHEMA.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetViewV1 {
    pub schema: String,
    pub view: String,
    pub state: ViewIntent,
}

impl SetViewV1 {
    pub fn new(view: impl Into<String>, state: ViewIntent) -> Self {
        Self {
            schema: SET_VIEW_SCHEMA.to_string(),
            view: view.into(),
            state,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionsActionV1 {
    pub schema: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
}

impl SessionsActionV1 {
    pub fn on(id: SessionId) -> Self {
        Self {
            schema: SESSIONS_SCHEMA.to_string(),
            session: Some(id),
            display_name: None,
        }
    }

    pub fn mint(display_name: Option<String>) -> Self {
        Self {
            schema: SESSIONS_SCHEMA.to_string(),
            session: None,
            display_name,
        }
    }
}

pub const MERE_NOTES: &str = "djinn.mere/v1/notes";
pub const NOTES_SOURCE: &str = "mere.notes";
pub const APPEND_NOTE_INTENT: &str = "mere.notes.append";
pub const APPEND_NOTE_SCHEMA: &str = "mere.notes.append/v1";
pub const SEARCH_NOTES_INTENT: &str = "mere.notes.search";
pub const SEARCH_NOTES_SCHEMA: &str = "mere.notes.search/v1";
pub const NOTE_FACET: &str = "mere.note";
pub const NOTE_SCHEME: &str = "notes://";

const NOTE_SUBJECT_MAX: usize = 200;
const NOTE_BODY_MAX: usize = 64 * 1024;
const NOTE_KIND_MAX: usize = 64;
const NOTE_EVIDENCE_MAX: usize = 32;
const NOTE_REF_MAX: usize = 2048;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppendNoteV1 {
    pub schema: String,
    pub kind: String,
    pub subject: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub evidence: Vec<String>,
}

impl AppendNoteV1 {
    pub fn new(kind: impl Into<String>, subject: impl Into<String>) -> Self {
        Self {
            schema: APPEND_NOTE_SCHEMA.into(),
            kind: kind.into(),
            subject: subject.into(),
            body: String::new(),
            evidence: Vec::new(),
        }
    }

    pub fn check(&self) -> Result<(), String> {
        if self.schema != APPEND_NOTE_SCHEMA {
            return Err(format!("unknown note schema {:?}", self.schema));
        }
        let kind_ok = |byte: u8| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-');
        if self.kind.is_empty()
            || self.kind.len() > NOTE_KIND_MAX
            || !self.kind.bytes().all(kind_ok)
        {
            return Err(format!(
                "a note kind is 1 to {NOTE_KIND_MAX} of a-z, 0-9, '.', '_' or '-'"
            ));
        }
        if self.subject.trim().is_empty()
            || self.subject.chars().count() > NOTE_SUBJECT_MAX
            || self.subject.contains(['\n', '\r'])
        {
            return Err(format!(
                "a note subject is one non-blank line of at most {NOTE_SUBJECT_MAX} characters"
            ));
        }
        if self.body.len() > NOTE_BODY_MAX {
            return Err(format!("a note body is at most {NOTE_BODY_MAX} bytes"));
        }
        if self.evidence.len() > NOTE_EVIDENCE_MAX {
            return Err(format!(
                "a note names at most {NOTE_EVIDENCE_MAX} evidence refs"
            ));
        }
        for reference in &self.evidence {
            if reference.is_empty()
                || reference.len() > NOTE_REF_MAX
                || reference.contains(char::is_whitespace)
            {
                return Err(format!(
                    "an evidence ref is a URL or address of at most {NOTE_REF_MAX} bytes, without whitespace"
                ));
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchNotesV1 {
    pub schema: String,
    pub text: String,
}

impl SearchNotesV1 {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            schema: SEARCH_NOTES_SCHEMA.into(),
            text: text.into(),
        }
    }
}

pub fn advertised(
    intent: &str,
    label: &str,
    explanation: &str,
    schema: &str,
    effect: IntentEffect,
) -> AdvertisedAction {
    AdvertisedAction {
        intent: IntentReference(intent.to_string()),
        label: label.to_string(),
        explanation: explanation.to_string(),
        payload_schema: schema.to_string(),
        input_form: None,
        effect,
        icon: None,
    }
}

pub const REMOTE_DOMAIN: &str = "mere.graphshell";
pub const REMOTE_MERE_SERVICE: &str = "/services/projection/mere";
pub const REMOTE_AMBIENT_SERVICE: &str = "/services/projection/ambient";
pub const REMOTE_MERE_ACTION: &str = "connect";
pub const REMOTE_AMBIENT_ACTION: &str = "ambient";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteRoute {
    Explicit,
    Ambient,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RemoteMereRequest {
    pub route: RemoteRoute,
    pub domain: String,
    pub application: String,
}

impl RemoteMereRequest {
    pub fn explicit(domain: impl Into<String>, application: impl Into<String>) -> Self {
        Self {
            route: RemoteRoute::Explicit,
            domain: domain.into(),
            application: application.into(),
        }
    }

    pub fn ambient(domain: impl Into<String>, application: impl Into<String>) -> Self {
        Self {
            route: RemoteRoute::Ambient,
            domain: domain.into(),
            application: application.into(),
        }
    }

    pub fn path(&self) -> String {
        let service = match self.route {
            RemoteRoute::Explicit => REMOTE_MERE_SERVICE,
            RemoteRoute::Ambient => REMOTE_AMBIENT_SERVICE,
        };
        format!("{service}/{}/app/{}", self.domain, self.application)
    }

    pub fn action(&self) -> &'static str {
        match self.route {
            RemoteRoute::Explicit => REMOTE_MERE_ACTION,
            RemoteRoute::Ambient => REMOTE_AMBIENT_ACTION,
        }
    }

    pub fn route_id(&self) -> String {
        match self.route {
            RemoteRoute::Explicit => format!("mere/{}", self.domain),
            RemoteRoute::Ambient => format!("ambient/mere/{}", self.domain),
        }
    }

    pub fn parse(domain: &str, path: &str, action: &str) -> Option<Self> {
        if domain != REMOTE_DOMAIN {
            return None;
        }
        let (route, rest) = if let Some(rest) = path.strip_prefix(REMOTE_MERE_SERVICE) {
            (RemoteRoute::Explicit, rest)
        } else if let Some(rest) = path.strip_prefix(REMOTE_AMBIENT_SERVICE) {
            (RemoteRoute::Ambient, rest)
        } else {
            return None;
        };
        let mut parts = rest.strip_prefix('/')?.split('/');
        let (mere, app, application, end) =
            (parts.next()?, parts.next()?, parts.next()?, parts.next());
        if end.is_some() || app != "app" || !segment(mere) || !segment(application) {
            return None;
        }
        let request = Self {
            route,
            domain: mere.to_string(),
            application: application.to_string(),
        };
        (request.action() == action).then_some(request)
    }

    pub fn named_by(&self, path_prefix: &str) -> bool {
        let path = self.path();
        path_prefix == path
            || path_prefix
                .strip_prefix(&path)
                .is_some_and(|rest| rest.starts_with('/'))
    }
}

fn segment(value: &str) -> bool {
    !value.is_empty() && !value.contains('/')
}

#[cfg(test)]
#[path = "wire/remote_tests.rs"]
mod remote_tests;
