#![doc(html_root_url = "https://docs.rs/platen/0.0.1")]

#[cfg(feature = "document-layout")]
pub mod document_scene;

pub mod accessibility;

mod limits;
mod saved_geometry;
pub use limits::FormeLimits;

pub mod panes;

pub mod workbench;

#[cfg(feature = "workspace-editor")]
pub mod workspace;

pub mod tree_projection;

pub mod projection_geometry;

pub use accessibility::project_tile_layout;
#[cfg(feature = "document-layout")]
pub use document_scene::build_document_scene;
pub use projection_geometry::{Axis, TreeBranch, TreeGeometry};
pub use tree_projection::{PlanSlot, ProjectionKind, TilePlan, WorkbenchPlan, project_tree};
pub use workbench::{SlotView, TileLayout, Workbench};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const STAGE: &str = "pre-alpha";
