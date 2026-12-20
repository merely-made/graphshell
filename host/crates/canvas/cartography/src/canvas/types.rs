use kernel::graph::NodeKey;
use mere::model::RelationSelector;
use scenograph::link::{LinkKey, LinkMarks};

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct EdgeCell {
    pub from: NodeKey,
    pub to: NodeKey,
    pub selector: RelationSelector,
}

impl EdgeCell {
    pub fn endpoint_pair(&self) -> (NodeKey, NodeKey) {
        if self.from <= self.to {
            (self.from, self.to)
        } else {
            (self.to, self.from)
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LinkAppearance {
    pub key: LinkKey,
    pub display_from: NodeKey,
    pub display_to: NodeKey,
    pub marks: LinkMarks,
    pub strength: f32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PointerButton {
    Left,
    Middle,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraView {
    pub offset: (f32, f32),
    pub zoom: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayoutFraming {
    pub nodes: usize,
    pub outside: usize,
    pub extent: [f32; 4],
    pub view: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub offset: (f32, f32),
    pub zoom: f32,
    pub yaw: f32,
    pub tilt: f32,
    pub pan_velocity: (f32, f32),
    pub view: (u32, u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeState {
    Open,
    Closed,
    Idle,
}

pub use scenograph::presentation::Silhouette as NodeShape;

pub use scenograph::presentation::Paint as Face;
