pub mod fold;
pub mod footprint;
mod frame;
pub use frame::{Frame, FrameKind, SceneFrame};
pub mod geometry;
pub mod link;
mod relation;
pub mod scene;
mod source_interner;
pub use relation::{RelationConstraint, RelationConstraintReport, RelationForm};
pub use source_interner::SourceInterner;
pub mod score;
pub mod subdivision;
mod table;
pub use table::{Table, TableBand, TableHeading};

pub use fold::{
    BoundaryBundle, Fold, FoldBoundary, FoldDirection, FoldEffect, FoldError, FoldRule, StandIn,
};
pub use footprint::Footprint;
pub use geometry::{Rect, Size2, Transform2, Vec2};
pub use link::{LinkKey, LinkMarks, LinkStratum};
pub use scene::{
    Backdrop, InstanceId, ProjectedItem, Region, Representation, RoutedRelation, Scene, SourceIx,
    SourceRef, Space, SpaceId,
};
pub use score::{
    Arrangement, AxisValue, Embedded, EmbeddingFallback, Geographic, Grid, HeldPlacement, Hold,
    HonoredHold, Hulls, IterationDepth, Kanban, LSystem, LSystemGrammar, Penrose, PenroseVariant,
    Placement, Radial, RadialAngularPolicy, RadialUnreachablePolicy, SCORE_VERSION, Score,
    ScoreItem, ScoreVersionError, Spiral, SpiralCurve, Stack, SubdivisionCount, Timeline,
    TimelineFallback, UnusedVertexPolicy,
};
pub use subdivision::{
    Crystal, Mosaic, Partition, PartitionForm, SET_CORE_WEIGHT, SET_SEPARATOR, Setscape,
};
