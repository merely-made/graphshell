use incipit::SessionId;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MereViewModel {
    pub mere_id: Option<uuid::Uuid>,
    pub title: String,
    pub status: ViewStatus,
    pub sessions: Vec<SessionEntry>,
    pub can_mint: bool,
    pub hide_graph: bool,
    pub hide_fit: bool,
    pub archive: Option<ArchiveModel>,
    pub placement: SessionPlacement,
    pub max_archive_nodes: Option<usize>,
    pub graph: GraphModel,
    pub source: Option<crate::GraphSource>,
    pub physics: bool,
    pub layout: String,
    pub layouts: Vec<(String, String)>,
    pub actions: Vec<HostAction>,
    pub notice: Option<String>,
    pub merge: Option<MergeModel>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MergeModel {
    pub source: SessionId,
    pub source_name: String,
    pub target_name: String,
    pub conflicts: Vec<MergeConflictEntry>,
    pub dropped: Vec<String>,
}

impl MergeModel {
    pub fn resolved(&self) -> bool {
        self.conflicts
            .iter()
            .all(|conflict| conflict.chosen.is_some())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MergeConflictEntry {
    pub key: String,
    pub label: String,
    pub base: String,
    pub source: String,
    pub target: String,
    pub add_as_new: bool,
    pub chosen: Option<MergeOption>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum MergeOption {
    Source,
    Target,
    Hand(String),
    AddAsNew,
}

impl MergeOption {
    pub fn token(&self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Target => "target",
            Self::Hand(_) => "hand",
            Self::AddAsNew => "add-as-new",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SessionPlacement {
    #[default]
    Beside,
    Overmap,
    Tier,
}

impl SessionPlacement {
    pub fn token(self) -> &'static str {
        match self {
            Self::Beside => "beside",
            Self::Overmap => "overmap",
            Self::Tier => "tier",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArchiveModel {
    pub entries: Vec<ArchiveEntry>,
    pub save_sessions: Vec<SessionId>,
    pub can_compose: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArchiveEntry {
    pub key: String,
    pub name: String,
    pub detail: String,
    pub can_open: bool,
    pub session: Option<SessionId>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum ViewStatus {
    #[default]
    Ready,
    Empty(StatusNote),
    Unavailable(StatusNote),
    Building(StatusNote),
}

impl ViewStatus {
    pub fn token(&self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Empty(_) => "empty",
            Self::Unavailable(_) => "unavailable",
            Self::Building(_) => "building",
        }
    }

    pub fn note(&self) -> Option<&StatusNote> {
        match self {
            Self::Ready => None,
            Self::Empty(note) | Self::Unavailable(note) | Self::Building(note) => Some(note),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StatusNote {
    pub message: String,
    pub action: Option<HostAction>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostAction {
    pub key: String,
    pub label: String,
}

impl HostAction {
    pub fn new(key: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SessionEntry {
    pub id: SessionId,
    pub name: String,
    pub detail: Option<String>,
    pub attached: bool,
    pub trashed: bool,
    pub steps: Vec<SessionStep>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum SessionStep {
    Switch,
    Fork,
    Branch,
    Merge,
    Trash,
    Restore,
}

impl SessionStep {
    pub fn token(self) -> &'static str {
        match self {
            Self::Switch => "switch",
            Self::Fork => "fork",
            Self::Branch => "branch",
            Self::Merge => "merge",
            Self::Trash => "trash",
            Self::Restore => "restore",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Switch => "Switch to",
            Self::Fork => "Fork",
            Self::Branch => "Branch",
            Self::Merge => "Merge into source",
            Self::Trash => "Trash",
            Self::Restore => "Restore",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphModel {
    pub nodes: Vec<NodeEntry>,
    pub relations: Vec<RelationEntry>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NodeEntry {
    pub key: String,
    pub label: String,
    pub state: NodeState,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NodeState {
    #[default]
    Available,
    Unavailable,
    Open,
    Dirty,
}

impl NodeState {
    pub fn token(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Unavailable => "unavailable",
            Self::Open => "open",
            Self::Dirty => "dirty",
        }
    }

    pub fn word(self) -> Option<&'static str> {
        match self {
            Self::Available => None,
            Self::Unavailable => Some("unavailable"),
            Self::Open => Some("open"),
            Self::Dirty => Some("unsaved"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MereNodeKind {
    Graph(NodeState),
    Session { attached: bool, trashed: bool },
    Archive { held: bool },
    Shelf,
    More,
}

impl MereNodeKind {
    pub fn token(self) -> &'static str {
        match self {
            Self::Graph(_) => "graph",
            Self::Session { .. } => "session",
            Self::Archive { .. } => "archive",
            Self::Shelf => "shelf",
            Self::More => "more",
        }
    }

    pub fn state(self) -> NodeState {
        match self {
            Self::Graph(state) => state,
            Self::Session { trashed: true, .. } => NodeState::Unavailable,
            Self::Session { attached: true, .. } => NodeState::Open,
            Self::Session { .. } | Self::Archive { .. } | Self::Shelf | Self::More => {
                NodeState::Available
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TierCard {
    Session(SessionId),
    Shelf,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RelationEntry {
    pub key: String,
    pub from: String,
    pub to: String,
    pub provenance: Provenance,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Provenance {
    Extracted,
    Authored,
    Suggested,
    Other(String),
}

impl Provenance {
    pub fn token(&self) -> &str {
        match self {
            Self::Extracted => "extracted",
            Self::Authored => "authored",
            Self::Suggested => "suggested",
            Self::Other(kind) => kind,
        }
    }
}
