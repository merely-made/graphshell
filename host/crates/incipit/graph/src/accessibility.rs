use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SurfaceId {
    Omnibar,
    CommandPalette,
    NodeFinder,
    ContextMenu,
    ConfirmDialog,
    NodeCreate,
    FrameRename,
    StatusBar,
    TreeSpine,
    NavigatorHost,
    TilePane,
    CanvasPane,
    BaseLayer,
    RosterPane,
    InspectorPane,
    StewardPane,
    GlossPane,
    ApparatusPane,
    CommsPane,
    WorkbenchPane,
}
