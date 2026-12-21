pub mod arrangement;
pub mod forme_document;

#[cfg(feature = "arrangement-store")]
pub mod store;

pub use arrangement::{
    Arrangement, ArrangementEdge, ArrangementEdgeKind, ArrangementNode, ArrangementNodeId,
    ArrangementNodeKind, GraphMemberId,
};
pub use forme_document::{FormeDocument, FormeId, FormeRef};

mod lens;
pub mod pressure;
mod subgraph;
mod topology;

pub use lens::*;
pub use subgraph::*;
pub use topology::*;

pub trait MemberId:
    Clone + Eq + std::hash::Hash + std::fmt::Debug + serde::Serialize + for<'de> serde::Deserialize<'de>
{
}

impl<T> MemberId for T where
    T: Clone
        + Eq
        + std::hash::Hash
        + std::fmt::Debug
        + serde::Serialize
        + for<'de> serde::Deserialize<'de>
{
}
