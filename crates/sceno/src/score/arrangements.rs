use super::*;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Arrangement {
    Spiral(Spiral),
    Grid(Grid),
    Geographic(Geographic),
    Hulls(Hulls),
    Stack(Stack),
    Penrose(Penrose),
    LSystem(LSystem),
    Timeline(Timeline),
    Kanban(Kanban),
    Embedded(Embedded),
    Radial(Radial),
    Partition(crate::Partition),
    Setscape(crate::Setscape),
    Mosaic(crate::Mosaic),
    Crystal(crate::Crystal),
    Table(crate::Table),
    Custom {
        id: String,
        config: serde_json::Value,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spiral {
    pub center: Vec2,
    pub spacing: f32,
    pub angle_radians: f32,
    pub curve: SpiralCurve,
}

impl Default for Spiral {
    fn default() -> Self {
        Self {
            center: Vec2::ZERO,
            spacing: 22.0,
            angle_radians: 2.399_963_3,
            curve: SpiralCurve::SquareRoot,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SpiralCurve {
    #[default]
    SquareRoot,
    Linear,
    Quadratic,
    Logarithmic,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Grid {
    pub origin: Vec2,
    pub cell: Vec2,
    pub columns: u32,
    pub gap: f32,
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            origin: Vec2::ZERO,
            cell: Vec2::new(64.0, 64.0),
            columns: 8,
            gap: 4.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Geographic {
    pub origin: Vec2,
    pub units_per_coordinate: f32,
    pub invert_y: bool,
}

impl Default for Geographic {
    fn default() -> Self {
        Self {
            origin: Vec2::ZERO,
            units_per_coordinate: 1.0,
            invert_y: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hulls {
    pub origin: Vec2,
    pub units_per_coordinate: f32,
    pub invert_y: bool,
    pub bounds: Rect,
}

impl Default for Hulls {
    fn default() -> Self {
        Self {
            origin: Vec2::ZERO,
            units_per_coordinate: 1.0,
            invert_y: true,
            bounds: Rect::new(Vec2::new(-256.0, -256.0), Size2::new(512.0, 512.0)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Stack {
    pub layer_gap: f32,
    pub row_gap: f32,
    pub center: Vec2,
}

impl Default for Stack {
    fn default() -> Self {
        Self {
            layer_gap: 180.0,
            row_gap: 110.0,
            center: Vec2::ZERO,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Penrose {
    pub variant: PenroseVariant,
    pub subdivision_count: SubdivisionCount,
    pub unused_vertices: UnusedVertexPolicy,
    pub center: Vec2,
    pub tile_scale: f32,
}

impl Default for Penrose {
    fn default() -> Self {
        Self {
            variant: PenroseVariant::default(),
            subdivision_count: SubdivisionCount::default(),
            unused_vertices: UnusedVertexPolicy::default(),
            center: Vec2::ZERO,
            tile_scale: 400.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PenroseVariant {
    #[default]
    Rhombus,
    KiteDart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SubdivisionCount {
    #[default]
    Auto,
    Explicit(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum UnusedVertexPolicy {
    #[default]
    LeaveEmpty,
    ClipToHull,
    HideTiling,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LSystem {
    pub grammar: LSystemGrammar,
    pub iteration_depth: IterationDepth,
    pub origin: Vec2,
    pub size: f32,
    pub rotation: f32,
    pub reverse_order: bool,
}

impl Default for LSystem {
    fn default() -> Self {
        Self {
            grammar: LSystemGrammar::default(),
            iteration_depth: IterationDepth::default(),
            origin: Vec2::ZERO,
            size: 400.0,
            rotation: 0.0,
            reverse_order: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LSystemGrammar {
    #[default]
    Hilbert,
    Koch,
    Dragon,
    Named(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum IterationDepth {
    #[default]
    Auto,
    Explicit(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    pub origin: Vec2,
    pub axis_length: f32,
    pub row_gap: f32,
    pub fallback: TimelineFallback,
}

impl Default for Timeline {
    fn default() -> Self {
        Self {
            origin: Vec2::ZERO,
            axis_length: 800.0,
            row_gap: 40.0,
            fallback: TimelineFallback::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TimelineFallback {
    #[default]
    LeaveInPlace,
    StackBelowOrigin,
    StackPastEnd,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kanban {
    pub origin: Vec2,
    pub column_gap: f32,
    pub row_gap: f32,
    pub column_order: Vec<String>,
    pub include_other_column: bool,
}

impl Default for Kanban {
    fn default() -> Self {
        Self {
            origin: Vec2::ZERO,
            column_gap: 240.0,
            row_gap: 80.0,
            column_order: Vec::new(),
            include_other_column: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Embedded {
    pub origin: Vec2,
    pub scale: f32,
    pub rotation: f32,
    pub fallback: EmbeddingFallback,
}

impl Default for Embedded {
    fn default() -> Self {
        Self {
            origin: Vec2::ZERO,
            scale: 400.0,
            rotation: 0.0,
            fallback: EmbeddingFallback::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EmbeddingFallback {
    #[default]
    LeaveInPlace,
    CollapseToOrigin,
    RingOutside,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Radial {
    pub center: Vec2,
    pub ring_spacing: f32,
    pub angular_policy: RadialAngularPolicy,
    pub rotation_offset: f32,
    pub unreachable_policy: RadialUnreachablePolicy,
}

impl Default for Radial {
    fn default() -> Self {
        Self {
            center: Vec2::ZERO,
            ring_spacing: 120.0,
            angular_policy: RadialAngularPolicy::default(),
            rotation_offset: 0.0,
            unreachable_policy: RadialUnreachablePolicy::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RadialAngularPolicy {
    #[default]
    Uniform,
    Weighted,
    HashSorted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RadialUnreachablePolicy {
    #[default]
    OuterRing,
    Center,
    LeaveInPlace,
}
