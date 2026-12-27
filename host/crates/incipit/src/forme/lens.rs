use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectionLens {
    Traversal,

    Arrangement,

    Containment,

    Semantic,

    Recency,

    All,
}

impl Default for ProjectionLens {
    fn default() -> Self {
        Self::Traversal
    }
}

impl ProjectionLens {
    pub fn primary_edge_families(&self) -> &[&str] {
        match self {
            Self::Traversal => &["traversal", "navigation-history"],
            Self::Arrangement => &["frame-member", "tile-member", "tab-neighbor"],
            Self::Containment => &["domain", "url-path", "user-folder"],
            Self::Semantic => &["user-grouped", "agent-derived"],
            Self::Recency => &[],
            Self::All => &[],
        }
    }
}
