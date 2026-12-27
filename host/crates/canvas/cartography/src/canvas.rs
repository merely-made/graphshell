use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use crate::canvas::scene_paint::{Camera, ScenePaintStyle};
use euclid::default::{Box2D, Point2D};
use genet_livery::LiveryDocument;
use genet_scripted_dom::{NodeId as DomNodeId, ScriptedDom};
use kernel::geometry::PortablePoint;
use kernel::graph::RelationClaim;
use kernel::graph::{FieldId, Graph, NodeKey};
use mere::model::RelationSelector;
use scenograph::link::LinkKey;
use seiche::{AffinitySpring, LayoutSnapshot, LayoutView};
pub use seiche::{
    NODE_BODY_DENSITY, NodeMaterial, SceneSpec, ball_and_chain_scene, bridge_scene, chain_scene,
    cradle_scene, domino_scene, drift_scene, drop_bowl_scene, fountain_scene, funnel_scene,
    galton_scene, mixer_scene, pyramid_scene, whirlpool_scene,
};

mod build;
#[cfg(test)]
mod build_tests;
mod seiche_bridge;
use build::{
    cluster_color, dark_scene_style, dedup_edges_weighted,
    sample_graph, surface_bg,
};
use paint_list_api::ColorF;
#[cfg(feature = "physics-engine")]
use seiche_bridge::build_simulation;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AffinityBlend {
    #[default]
    Blend,
    ContentOnly,
    StructuralOnly,
}

fn blend_affinity_pairs(
    structural: Option<&crate::signals::AffinityScores>,
    content: Option<&[(NodeKey, NodeKey, f32)]>,
) -> Vec<(NodeKey, NodeKey, f32)> {
    let canon = |a: NodeKey, b: NodeKey| if a <= b { (a, b) } else { (b, a) };
    let mut weights: std::collections::HashMap<(NodeKey, NodeKey), f32> =
        std::collections::HashMap::new();
    if let Some(s) = structural {
        for &((a, b), w) in &s.pairs {
            weights.insert(canon(a, b), w.clamp(0.0, 1.0));
        }
    }
    if let Some(c) = content {
        for &(a, b, w) in c {
            let slot = weights.entry(canon(a, b)).or_insert(0.0);
            *slot = 1.0 - (1.0 - *slot) * (1.0 - w.clamp(0.0, 1.0));
        }
    }
    weights.into_iter().map(|((a, b), w)| (a, b, w)).collect()
}

mod types;
pub use crate::signals::{BridgeMetric, ImportanceMetric};
pub use types::{
    CameraView, EdgeCell, Face, LayoutFraming, LinkAppearance, NodeShape, NodeState, PointerButton,
    Viewport,
};

pub mod cartography_scene;
pub mod coupling_paint;
pub mod scene_paint;

pub mod sprite_hull;
pub mod underlay;

pub use crate::MERE_GRAPH_ADAPTER;
pub use crate::signals::ChannelRegistry;
pub use cartography_scene::{
    CANVAS_LAYOUT_STRATEGIES, CanvasStrategyProjection, CartographySceneOptions,
    build_projection_request, project_canvas_lens, project_canvas_strategy,
    project_canvas_strategy_with_score, project_canvas_strategy_with_score_for_view,
    project_canvas_subgraph, project_with, signal_overlays,
};

pub mod palette;
pub use palette::DerivedFacePalette;
pub mod text_palette;
pub use text_palette::{TEXT_FACE_CONTRAST, TextFacePalette};
pub mod inline_face;
pub use inline_face::{
    INLINE_FACE_MIN_DEVICE_PX, InlineFace, InlineFaces, inline_face_address, inline_face_commands,
    inline_face_style, inline_face_url,
};
pub mod theme;
pub use theme::{CanvasRoles, CanvasTheme};

mod area_share;
mod layout_stats;
#[cfg(feature = "meaning")]
pub mod canvas_search;
mod coupling_trace;
mod edge_cells;
mod hides;
#[cfg(feature = "meaning")]
pub mod field_bridge;
mod fields;
mod fold_paint;
pub use fold_paint::{FoldEndpoint, FoldRoute};
mod forme_region;
#[cfg(feature = "meaning")]
pub use canvas_search::CanvasSearchSurface;
#[cfg(feature = "meaning")]
pub use field_bridge::{build_query_similarity_field, register_query_similarity_field};
pub use forme_region::{FormeCell, FormeRegion};
pub mod camera_host;
pub mod controls;
mod elapsed;
pub mod face_alignment;
pub mod fold_projection;
mod folds;
pub mod gestures;
pub mod physics_controls;
pub mod physics_form;
pub mod saved_scene;
pub mod scene_host;
pub use folds::FoldBadge;
mod face_icon;
mod frame;
pub use frame::RouteEmphasis;
mod frame_profile;
pub use frame_profile::CanvasFrameProfile;
pub use seiche::{
    DEFAULT_BUDGET_SHARE, ElapsedStepConfig, ElapsedStepReport, FALLBACK_DISPLAY_PERIOD, PaceStats,
    Speed, StepBudget, display_period,
};
mod cull;
mod host_results;
mod input;
mod member_lifetimes;
mod resolved_image_cache;
pub use resolved_image_cache::DEFAULT_RESOLVED_IMAGE_CACHE_BYTES;

mod ambient;
mod community_lane;
pub use ambient::{AmbientSim, GameOfLife, NBody, ParticleLife, SandFall, Tincture};

use seiche::Physics;

mod backdrop_digest;
mod backdrop_paint;
pub mod backdrop_surface;
mod board_camera;
pub mod board_relations;
pub mod board_scene;
pub mod card_view;
pub mod card_motion;
#[cfg(feature = "gpu")]
pub mod physics_device;
#[cfg(feature = "gpu")]
pub use physics_device::{PhysicsDevice, physics_device_for};
pub mod scene_motion;
pub mod composition;
mod dynamics_inspection;
mod dynamics_record;
pub mod node_billboard;
mod node_looks;
mod node_places;
mod outline;
pub use outline::{MapOutline, OutlineChange};
mod node_tier;
pub use node_tier::{
    DEFAULT_MAX_DOM_GNODES, DEFAULT_MIN_DOM_SIDE_PX, DEFAULT_MIN_FACE_SIDE_PX, NodeTierStats,
};
#[cfg(feature = "gpu-nodes")]
pub use node_tier::{GpuNodeDevice, GpuNodeTarget, gpu_node_device_for};
mod node_presentation;
mod projection_marks;
mod tracked;
use tracked::Tracked;
pub mod relationship_topology;
pub use dynamics_inspection::{
    DynamicsInspection, DynamicsSubject, DynamicsTarget, DynamicsTopologyMode,
    DynamicsTopologyOrigin, DynamicsTopologyRow, MemberDynamics,
};
pub mod dynamics_recipe;
pub mod dynamics_spec;
mod law_inputs;
pub mod physics_catalog;
mod physics_view;
mod projection_backdrops;
#[cfg(feature = "physics-engine")]
pub mod projection_dynamics;
pub mod schedule;
pub use board_relations::BoardRelation;
pub use board_scene::{
    BoardBackdrop, BoardCard, BoardFit, BoardFootprint, BoardRect, BoardScene, BoardText,
    BoardTransform, backdrop_color,
};
pub use composition::{CompositionRefusal, GroupSource, PhysicsComposition, PhysicsGrouping};
pub use dynamics_record::DynamicsReport;
pub use card_motion::{BoardItem, CardMotion};
// Keep existing git consumers buildable until both application branches use CardMotion.
pub use card_motion::CardMotion as PhysicsBoard;
pub use physics_catalog::{
    CANVAS_PHYSICS_DEPTH_SOURCES, CANVAS_PHYSICS_KIND_SOURCES, CANVAS_PHYSICS_LAWS,
    CANVAS_PHYSICS_MASS_SOURCES, CANVAS_PHYSICS_OVERLAYS, CANVAS_PHYSICS_PROFILES, LayoutStats,
    OverlayRefusal, PhysicsDepthSource, PhysicsKindSource, PhysicsLaw, PhysicsMassSource,
    PhysicsOverlay, PhysicsProfile,
};
pub use physics_view::PhysicsChoice;
pub mod channels;
#[cfg(feature = "meaning")]
pub mod meaning;
#[cfg(feature = "meaning-gpu")]
pub mod meaning_device;
#[cfg(feature = "meaning")]
mod meaning_job;
#[cfg(feature = "meaning")]
mod meaning_lane;
#[cfg(not(feature = "meaning"))]
mod meaning_off;
#[cfg(not(feature = "meaning"))]
use meaning_off as meaning;
#[cfg(feature = "meaning-gpu")]
pub mod meaning_model;
pub use channels::{Channel, ChannelFamily, ChannelValues};
#[cfg(feature = "meaning")]
pub use meaning::{
    Embedded, LexicalMeaning, MeaningBackend, MeaningEngine, MeaningParams, MeaningSnapshot,
    ProviderMeaning,
};
pub use schedule::{CAPTURED_ARRANGEMENT, PhysicsStage, StageStop};

const SETTLE_TICKS: u32 = 360;
const SIZE_RESETTLE_TICKS: u32 = 90;
pub const SIZE_TIERS: [f32; 5] = [24.0, 36.0, 56.0, 84.0, 120.0];
pub use seiche::TICK_DT;
pub use seiche::Transport as PhysicsTransport;
pub use seiche_bridge::UnavailableTransport;
const AFFINITY_MIN_SIMILARITY: f32 = 0.1;
const BRIDGE_THRESHOLD: f32 = 0.5;
const GLOSS_CLUSTER_RING_FACTOR: f32 = 1.7;
const GLOSS_BRIDGE_RING_FACTOR: f32 = 2.5;
const GLOSS_CLUSTER_RING_ALPHA: f32 = 0.9;
const GLOSS_BRIDGE_RING_RGBA: [f32; 4] = [0.95, 0.96, 1.0, 0.92];
pub const WHEEL_PAN_SCALE: f32 = 40.0;
const ZOOM_STEP: f32 = 1.15;
const PAN_DECAY: f32 = 0.85;
const FOLLOW_EASE_SECONDS: f32 = 0.25;
const MIN_ZOOM: f32 = 0.1;
const SMALLEST_ZOOM: f32 = 0.001;
const MAX_ZOOM: f32 = 8.0;
const CLICK_SLOP: f32 = 4.0;
const ORBIT_YAW_PER_PX: f32 = 0.005;
const ORBIT_TILT_PER_PX: f32 = 0.004;
const EDGE_PICK_TOL: f32 = 6.0;
const NODE_HALF: f32 = 18.0;
const FACE_INSET: f32 = 0.72;

#[derive(Clone, Copy)]
struct Drag {
    node: NodeKey,
    press: (f32, f32),
    moved: bool,
}

#[derive(Clone, Copy)]
struct EmptyPress {
    press: (f32, f32),
    last: (f32, f32),
    panning: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContextRequest {
    pub at: (f32, f32),
    pub node: Option<uuid::Uuid>,
}

#[derive(Clone)]
struct FoldViewState {
    folds: Vec<incipit::curation::FoldRecord>,
    selected: HashSet<NodeKey>,
    selected_links: HashSet<LinkKey>,
    selected_link_appearances: HashMap<LinkKey, (NodeKey, NodeKey)>,
}

pub type WithdrawPolicy = Box<dyn Fn(&mere::model::SemanticStatement) -> bool + Send + Sync>;

pub struct Canvas {
    last_translation_error: Option<paint_list_render::TranslationError>,
    graph: Graph,
    reconciled: Option<kernel::graph::GraphInputKey>,
    sizes_sent: bool,
    laws_built_from: Option<physics_catalog::LawKey>,
    described_keys: reader::DescribedKeyRegistry,
    cache_memberships: HashMap<NodeKey, (uuid::Uuid, kernel::graph::SurfaceNodeLifetime)>,
    result_owner: Arc<()>,
    physics: Tracked<Physics>,
    stepping: stepping::Stepping,
    #[cfg(feature = "gpu")]
    physics_device: Option<PhysicsDevice>,
    frame_timestamp: Option<std::time::Duration>,
    elapsed_step: Option<ElapsedStepReport>,
    physics_paused: bool,
    view: Tracked<LayoutView>,
    node_document: LiveryDocument<ScriptedDom>,
    gnode_of: HashMap<NodeKey, DomNodeId>,
    stage_node: DomNodeId,
    stage_style: String,
    caption_color: Option<[u8; 3]>,
    camera: Camera,
    style: ScenePaintStyle,
    backdrop: ColorF,
    content_backdrop: bool,
    content_backdrop_scale: f32,
    wash: backdrop_paint::WashPresentation,
    projection_backdrops: Vec<projection_backdrops::ResolvedBackdrop>,
    generation: u64,
    cursor: (f32, f32),
    pan_velocity: (f32, f32),
    fit_visible_on_next_frame: bool,
    follow: bool,
    middle_drag: Option<(f32, f32)>,
    orbit_drag: Option<(f32, f32)>,
    drag: Option<Drag>,
    pinned_nodes: HashSet<NodeKey>,
    node_tier: node_tier::NodeTier,
    grammar: attention::GrammarState,
    strategy_regions: Vec<crate::ProjectedRegion>,
    mosaic: mosaic::MosaicState,
    territory_field: bool,
    graph_grammar: bool,
    grammar_labels_at_rest: bool,
    node_font: Option<Vec<u8>>,
    caption_min_px: Option<f32>,
    caption_scale: f32,
    looks: node_looks::LookTable,
    places: node_places::Places,
    body_scratch: Vec<frame::bodies::ScreenBody>,
    sites: site_ranks::SiteRanks,
    withdraw_policy: Option<WithdrawPolicy>,
    category_colors: Vec<[u8; 3]>,
    field_drag: Option<fields::FieldDrag>,
    forme_region: Option<FormeRegion>,
    forme_guides: Option<(uuid::Uuid, bool)>,
    forme_held: HashSet<NodeKey>,
    route: Option<RouteEmphasis>,
    selected: HashSet<NodeKey>,
    first_selected: Option<NodeKey>,
    selected_links: HashSet<LinkKey>,
    selected_link_appearances: HashMap<LinkKey, (NodeKey, NodeKey)>,
    hidden_edges: Tracked<HashSet<EdgeCell>>,
    hidden_links: Tracked<HashSet<LinkKey>>,
    hidden_assertions: Tracked<HashSet<String>>,
    link_path_response: responsive_links::LinkPathResponse,
    occurrence_edges: Option<Vec<(NodeKey, NodeKey)>>,
    physics_view_revision: u64,
    active_field: Option<FieldId>,
    hidden_fields: HashSet<FieldId>,
    node_states: Tracked<HashMap<NodeKey, NodeState>>,
    node_shapes: Tracked<HashMap<NodeKey, NodeShape>>,
    node_faces: HashMap<uuid::Uuid, Face>,
    derived_face_palette: DerivedFacePalette,
    derived_face_cache: HashMap<pictograph::FaceKey, (Vec<u8>, face_icon::DecodedIcon)>,
    node_sizes: Tracked<HashMap<uuid::Uuid, f32>>,
    node_sprites: HashMap<uuid::Uuid, String>,
    node_sprite_hulls: HashMap<uuid::Uuid, Vec<(f32, f32)>>,
    scene_sprite_textures: HashMap<String, (Arc<Vec<u8>>, u32, u32)>,
    resolved_images: resolved_image_cache::ResolvedImageCache,
    pending_image_requests: BTreeMap<[u8; 32], kernel::types::ImageRef>,
    requested_images: HashSet<[u8; 32]>,
    ambient: Option<Box<dyn AmbientSim>>,
    ambient_tincture: Tincture,
    node_materials: HashMap<uuid::Uuid, seiche::NodeMaterial>,
    size_by_degree: bool,
    size_by_importance: bool,
    size_by_recency: bool,
    importance_metric: crate::signals::ImportanceMetric,
    pub(crate) channels: crate::signals::ChannelRegistry,
    last_strategy_inputs: Option<(String, u64, u64, u64, u32, u32, Option<NodeKey>)>,
    strategy_graph_memo: std::sync::Mutex<Option<strategy_inputs::StrategyGraphMemo>>,
    link_memo: std::sync::Mutex<edge_cells::LinkMemo>,
    strategy_footprint_revision: u64,
    strategy_footprints: HashMap<NodeKey, f32>,
    show_community_rings: bool,
    offthread_wake: Option<armillary::Wake>,
    community_actor: Option<community_lane::CommunityActor>,
    show_bridge_rings: bool,
    bridge_metric: crate::signals::BridgeMetric,
    cluster_by_affinity: bool,
    installed_affinity_revision: Option<kernel::graph::GraphInputKey>,
    content_affinity: Option<Vec<(NodeKey, NodeKey, f32)>>,
    content_affinity_dirty: bool,
    affinity_force_installed: bool,
    affinity_blend: AffinityBlend,
    gloss_strategy: Option<String>,
    gloss_positions: Option<HashMap<NodeKey, PortablePoint>>,
    gloss_cache_inputs: Option<(
        String,
        kernel::graph::GraphInputKey,
        u32,
        u32,
        bool,
        bool,
        Option<Vec<NodeKey>>,
        Option<NodeKey>,
    )>,
    gloss_overlays: Vec<crate::signals::Overlay>,
    gloss_scope_selection: bool,
    gloss_size_by_importance: bool,
    weighted_edges: std::cell::RefCell<gloss::WeightedEdges>,
    height_by_degree: bool,
    marquee: Option<(f32, f32)>,
    empty_press: Option<EmptyPress>,
    self_link_press: Option<(LinkAppearance, (f32, f32))>,
    context_request: Option<ContextRequest>,
    ctrl: bool,
    shift: bool,
    alt: bool,
    view_w: u32,
    view_h: u32,
    active_strategy: Option<String>,
    strategy_positions: Option<Vec<(NodeKey, PortablePoint)>>,
    paused_positions: Option<Vec<(NodeKey, PortablePoint)>>,
    projection_score: Option<sceno::Score>,
    projection_representations: Tracked<HashMap<NodeKey, sceno::Representation>>,
    projection_marks: Tracked<HashMap<NodeKey, scenograph::presentation::NodeMark>>,
    graph_view_epoch: u64,
    node_rule_representations: Tracked<HashMap<uuid::Uuid, sceno::Representation>>,
    node_rule_marks: Tracked<HashMap<uuid::Uuid, scenograph::presentation::NodeMark>>,
    roles: roles::ArrangementRoles,
    physics_law: PhysicsLaw,
    physics_overlays: Vec<PhysicsOverlay>,
    physics_kind_source: PhysicsKindSource,
    physics_group_source: PhysicsKindSource,
    meaning: meaning::MeaningState,
    physics_mass_source: PhysicsMassSource,
    physics_depth_source: PhysicsDepthSource,
    physics_composition: Option<composition::PhysicsComposition>,
    schedule: Option<schedule::ScheduleRun>,
    dynamics: dynamics_record::DynamicsRecord,
    #[cfg(test)]
    law_rebuilds: usize,
    restored_score_hold: Option<(String, u64, u64, u64)>,
    scope: Option<Vec<NodeKey>>,
    exact_scope: Option<std::collections::BTreeSet<uuid::Uuid>>,
    folds: Vec<incipit::curation::FoldRecord>,
    fold_press: Option<(incipit::curation::FoldId, (f32, f32))>,
    fold_badge_nodes: Vec<(DomNodeId, DomNodeId, String)>,
    fold_undo: Vec<FoldViewState>,
    fold_redo: Vec<FoldViewState>,
    render_gnodes_as_dom: bool,
}

impl Default for Canvas {
    fn default() -> Self {
        Self::new()
    }
}

mod actions;

mod attention;
mod cartography;
mod framing;
mod gloss;
mod grammar_view;
mod lifecycle;
pub mod link_reading;
pub mod link_suggestions;
pub mod mosaic;
mod nodes;
mod reader;
pub mod responsive_link_adapter;
pub mod responsive_links;
mod roles;
pub mod scene_axes;
mod scene_regions;
mod scene_state;
mod selection;
mod site_ranks;
mod source_time;
mod stepping;
mod strategy;
mod strategy_inputs;
mod suggestions;
pub mod territory;
mod view;

pub use actions::{
    AdvertisedAction, ArrangementAction, DRAG_INTENT, DRAG_SCHEMA, IntentEffect, IntentReference,
    PIN_INTENT, PIN_SCHEMA, PermittedActions,
};
pub const HOME_FRAMES: u32 = 18;
pub const SETTLE_SPEED_FLOOR: f32 = 1.0;
pub use reader::{CanvasDescription, DESCRIBED_ITEMS, DescribedItem};
pub use roles::{SETTLED_ARRANGEMENT, StopReturn};
pub use seiche::{Axes, DEFAULT_ANCHOR_STIFFNESS, Role, RoleTable};
pub use source_time::{SourceTimeCanvas, SourceTimeSelection};

#[cfg(test)]
pub(crate) mod tests;
