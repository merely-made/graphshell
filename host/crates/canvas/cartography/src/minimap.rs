use kernel::geometry::PortableRect;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MinimapDescriptor {
    pub bounds: PortableRect,
    pub viewport_window: Option<PortableRect>,
    pub overlays_retained: Vec<MinimapOverlayKind>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MinimapOverlayKind {
    ClusterHalo,
    ActivityHeat,
    BridgeEmphasis,
    ImportanceScale,
    EdgeWeight,
}
