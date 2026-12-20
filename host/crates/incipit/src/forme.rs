pub mod arrangement;
pub mod forme_document;

#[cfg(feature = "arrangement-store")]
pub mod store;

pub use arrangement::{
    Arrangement, ArrangementEdge, ArrangementEdgeKind, ArrangementNode, ArrangementNodeId,
    ArrangementNodeKind, GraphMemberId,
};
pub use forme_document::{FormeDocument, FormeId, FormeRef};

mod layout;
mod lens;
mod member;
mod nav;
pub mod parity;
pub mod pressure;
mod query;
pub mod reconciliation;
mod subgraph;
mod topology;
mod tree;

pub use layout::*;
pub use lens::*;
pub use member::*;
pub use nav::*;
pub use query::*;
pub use subgraph::*;
pub use topology::*;
pub use tree::*;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn zero() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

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
