use petgraph::Directed;
use petgraph::stable_graph::{EdgeIndex, NodeIndex};
use uuid::Uuid;

pub type SurfaceNodeKey = NodeIndex;

pub type NodeKey = SurfaceNodeKey;

pub type EdgeKey = EdgeIndex;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResourceEdgeKey(EdgeIndex);

impl ResourceEdgeKey {
    pub(crate) fn from_raw(key: EdgeIndex) -> Self {
        Self(key)
    }

    pub(crate) fn raw(self) -> EdgeIndex {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RelationKey {
    Surface(EdgeKey),
    Resource(ResourceEdgeKey),
}

pub type GraphDirection = Directed;

pub type GraphIndex = petgraph::graph::DefaultIx;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct GraphViewId(Uuid);

impl GraphViewId {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn from_uuid(id: Uuid) -> Self {
        Self(id)
    }

    pub fn as_uuid(self) -> Uuid {
        self.0
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Default for GraphViewId {
    fn default() -> Self {
        Self::new()
    }
}

pub(crate) use mere::model::UuidAsBytes;
