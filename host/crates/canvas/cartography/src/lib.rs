#![doc(html_root_url = "https://docs.rs/cartography/0.0.1")]

pub mod adapters;
#[cfg(feature = "canvas")]
pub mod canvas;
#[cfg(feature = "canvas")]
pub mod document_map;
#[cfg(feature = "canvas")]
pub mod arrangement_facets;
#[cfg(feature = "canvas")]
pub mod saved_scene;
#[cfg(feature = "canvas")]
pub mod scene_facets;
pub mod minimap;
pub mod overlay;
pub mod projection;
pub mod reading;
pub mod representation;
pub mod request;
pub mod scene_out;
pub mod signals;
pub mod spiral_score;
pub mod strategy;

pub use adapters::{changes, matrix};
pub use minimap::{MinimapDescriptor, MinimapOverlayKind};
pub use overlay::Overlay;
pub use projection::{
    PositionedEdge, PositionedNode, ProjectedRegion, Projection, ProjectionMetadata,
};
pub use reading::{
    ActorScope, GRAPH_READING_REGISTRY_SCHEMA, GraphReadingProfile, GraphReadingRegistry,
    ReadingEmphasis, ReadingSurface, default_graph_reading_registry,
};
pub use representation::{
    BehaviorBinding, ConditionOperation, GRAPH_REPRESENTATION_REGISTRY_SCHEMA,
    GraphRepresentationRegistry, HostBehavior, HostGesture, PrimitiveBody, PrimitiveProfile,
    RepresentationCondition, RepresentationLadder, RepresentationMeasure, RepresentationProfile,
    RepresentationRung, RepresentationState, default_graph_representation_registry,
    default_representation_ladder,
};
pub use request::{
    AxisValue, FormFactor, NodeFilter, ProjectionDimension, ProjectionRequest, TargetSize,
    ViewIntent,
};
pub use scene_out::{CoveredScene, MERE_GRAPH_ADAPTER, scene_from_projection};
pub use signals::{
    AffinityScores, BridgeNodes, COORDS_HOST, COORDS_SPECTRAL, Cluster, ClusterSet,
    ImportanceWeights, IntelligenceSignals, NodeEmbeddings, NodeOrder, NodeRings, ORDER_RECENCY,
    ORDER_TIMELINE, RINGS_FOCUS, Signal, SignalFault, SignalKind, WEIGHT_DEGREE, WEIGHT_RECENCY,
};
pub use spiral_score::{MereSpiralProjection, project_spiral_score, project_spiral_score_for_view};
pub use strategy::LayoutStrategy;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const STAGE: &str = "pre-alpha";
