use petgraph::Directed;
use petgraph::stable_graph::{EdgeIndex, NodeIndex};
use rkyv::{
    Archive, Archived, Deserialize, Place, Resolver, Serialize,
    rancor::Fallible,
    with::{ArchiveWith, DeserializeWith, SerializeWith},
};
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

pub(crate) struct LogIdAsString;

impl ArchiveWith<muniment::LogId> for LogIdAsString {
    type Archived = Archived<String>;
    type Resolver = Resolver<String>;

    fn resolve_with(field: &muniment::LogId, resolver: Self::Resolver, out: Place<Self::Archived>) {
        field.as_str().to_string().resolve(resolver, out);
    }
}

impl<S> SerializeWith<muniment::LogId, S> for LogIdAsString
where
    S: Fallible + ?Sized,
    String: Serialize<S>,
{
    fn serialize_with(
        field: &muniment::LogId,
        serializer: &mut S,
    ) -> Result<Self::Resolver, S::Error> {
        field.as_str().to_string().serialize(serializer)
    }
}

impl<D> DeserializeWith<Archived<String>, muniment::LogId, D> for LogIdAsString
where
    D: Fallible + ?Sized,
    Archived<String>: Deserialize<String, D>,
{
    fn deserialize_with(
        field: &Archived<String>,
        deserializer: &mut D,
    ) -> Result<muniment::LogId, D::Error> {
        let raw: String = field.deserialize(deserializer)?;
        Ok(muniment::LogId::new(raw))
    }
}
