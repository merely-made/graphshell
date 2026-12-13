// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The canvas as a reusable, **window-agnostic content-root** — the graph's
//! spatial presentation (build item 1D of the genet-as-host flip; S1 of the
//! modular integration plan).
//!
//! [`Canvas`] owns the graph, its [`seiche::Simulation`], the camera, and the
//! pre-materialized abs-pos node-children pool. It exposes:
//!
//! - [`Canvas::frame`] — advance one frame at a given viewport and return the
//!   composited `netrender::Scene` plus whether another frame is needed (the sim
//!   still settling, pan still gliding, or a node being dragged). It does **not**
//!   present — the host (a winit bin, or meerkat's content-root) rasterizes +
//!   composites the returned scene.
//! - Semantic input methods ([`pointer_down`](Canvas::pointer_down) /
//!   [`pointer_up`](Canvas::pointer_up) / [`cursor_moved`](Canvas::cursor_moved) /
//!   [`wheel`](Canvas::wheel) / [`set_ctrl`](Canvas::set_ctrl) /
//!   [`reseed`](Canvas::reseed)), each returning whether a redraw is needed. The
//!   host maps its raw events (winit, genet input, …) onto these; the canvas
//!   never sees a window.
//!
//! The three composited layers (per the §6 plan): the [`crate::canvas::underlay`]
//! scene-paint underlay (edges + demoted off-screen node rects + coupling
//! overlays) under one camera transform; the on-screen nodes as abs-pos genet
//! DOM children (laid out incrementally, moved per-frame by inline transform on
//! the `RepaintOnly` path); and a screen-space marquee rubber-band when active.
//!
//! The sample graph, simulation, node-children pool, and the small paint/DOM
//! helpers live in [`mod@build`].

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
/// The declarative scene catalog, re-exported so hosts (and the standalone bin) can load
/// a scene by name without depending on `seiche` directly. (Physics scenes P4a.)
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
    build_pool_dom, cluster_color, dark_scene_style, dedup_edges, dedup_edges_weighted,
    sample_graph, surface_bg,
};
use paint_list_api::ColorF;
#[cfg(feature = "physics-engine")]
use seiche_bridge::build_simulation;

/// Build the seiche [`AffinitySpring`] from a cartography [`AffinityScores`](crate::signals::AffinityScores)
/// signal: flatten the `((a, b), weight)` pairs into the force's `(a, b, weight)` triples at the
/// default stiffness / rest length. (Graph signals — P4.)
fn build_affinity_spring(scores: &crate::signals::AffinityScores) -> AffinitySpring {
    AffinitySpring::new(scores.pairs.iter().map(|&((a, b), w)| (a, b, w)))
}

/// How the affinity force combines its two signals — **structural** (Jaccard over topology) and
/// **content** (cosine over node embeddings) — when both are available under the
/// [`cluster_by_affinity`](Canvas::set_cluster_by_affinity) toggle. (burn brief Lane 5 — P6,
/// blended affinity.)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AffinityBlend {
    /// Draw a pair together if *either* signal likes it, harder if both — a noisy-OR of the two
    /// weights (`1 − (1−s)(1−c)`, bounded to `0..=1`). Topology and meaning as complementary
    /// clustering forces; degrades to whichever signal is present (structural alone when no content
    /// is injected). The default.
    #[default]
    Blend,
    /// The injected content signal supersedes structural whenever present (the original P5
    /// behavior); structural is the fallback when no content is injected.
    ContentOnly,
    /// Structural Jaccard only; ignore any injected content signal.
    StructuralOnly,
}

/// Merge the structural and content affinity signals into one `(a, b, weight)` pair list by a
/// **noisy-OR** of their weights: a pair present in either signal is emitted, and one present in
/// both is boosted (`w = 1 − (1−s)(1−c)`, so 0.8 with 0.8 → 0.96). Either `None` means that source
/// does not contribute. Weights are clamped to `0..=1` first. (burn brief Lane 5 — P6.)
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

// The graph-scene paint lane, merged from platen in the 2026-07-09
// decomposition (platen is the pane home now; the canvas is the graph-truth
// presentation library):
/// Cartography projection-request derivation + the layout-strategy catalog.
pub mod cartography_scene;
/// Visual couplings → paint overlays (the numen field paint pass).
pub mod coupling_paint;
/// Render a cartography `Projection` into a `paint_list_api` paint list.
pub mod scene_paint;

/// Sprite collider-hull tracing (RGBA → face-normalized convex hull), promoted
/// from meerkat at the 2026-07-18 harvest so every host shares one tracer.
pub mod sprite_hull;
/// The canvas scene-paint underlay (edges + demoted node rects + overlays).
pub mod underlay;

pub use crate::MERE_GRAPH_ADAPTER;
/// The channel registry the free projection functions read their facts from
/// (dynamics grammar plan, F87).
pub use crate::signals::ChannelRegistry;
pub use cartography_scene::{
    CANVAS_LAYOUT_STRATEGIES, CanvasStrategyProjection, CartographySceneOptions,
    build_projection_request, project_canvas_lens, project_canvas_strategy,
    project_canvas_strategy_with_score, project_canvas_strategy_with_score_for_view,
    project_canvas_subgraph, project_with, signal_overlays,
};

/// The node accent palette every representation of a node tints from.
pub mod palette;
pub use palette::DerivedFacePalette;
/// Face palettes clamped to read against a line of text's ground.
pub mod text_palette;
pub use text_palette::{TEXT_FACE_CONTRAST, TextFacePalette};
/// Faces inline in text: the shared sizing and the paths a host paints.
pub mod inline_face;
pub use inline_face::{
    INLINE_FACE_MIN_DEVICE_PX, InlineFace, InlineFaces, inline_face_address, inline_face_commands,
    inline_face_style, inline_face_url,
};
/// The Map's theme roles, resolved once for every host.
pub mod theme;
pub use theme::{CanvasRoles, CanvasTheme};

mod area_share;
/// Query similarity over the canvas: the embedding→numen field bridge and the
/// search surface built on it. Homed here in the 2026-08-12 eidetic reorg —
/// they are canvas glue (numen fields over placed nodes) that had been parked
/// in the intel tier, where nothing consumed them.
#[cfg(feature = "meaning")]
pub mod canvas_search;
mod coupling_trace;
mod edge_cells;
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
/// What a host implements to use the camera, command and face helpers.
pub mod camera_host;
/// Camera, arrangement and physics commands a host's controls share.
pub mod controls;
mod elapsed;
/// Whether each node's face sits on its body, read back for receipts.
pub mod face_alignment;
pub mod fold_projection;
mod folds;
/// Wheel, touch and keyboard-pan policy and camera arithmetic.
pub mod gestures;
/// Arrangement and physics actions a host's controls apply.
pub mod physics_controls;
/// The physics composition form both hosts render: fields, choices,
/// read-back, validation and the edit they ask for.
pub mod physics_form;
/// The scene both hosts persist, captured from and restored onto the canvas.
pub mod saved_scene;
/// Opening a graph on its saved scene and driving its arrangement.
pub mod scene_host;
pub use folds::FoldBadge;
mod frame;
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

/// Ambient-sim backdrops (non-rapier liveliness painted behind the graph): Conway's
/// [`GameOfLife`] is the first. (Physics scenes P5.)
mod ambient;
mod community_lane;
pub use ambient::{AmbientSim, GameOfLife, NBody, ParticleLife, SandFall, Tincture};

/// The physics backend now lives in seiche (`seiche::runtime`), so the canvas,
/// the remote board and any other host share one inline/actor implementation.
use seiche::Physics;

mod backdrop_digest;
mod backdrop_paint;
pub mod backdrop_surface;
/// The board's camera and the links its law reads (stack-lift D3).
mod board_camera;
/// A board's edges between cards.
pub mod board_relations;
/// A board scene: the cards and backdrops of a scene that is not a graph,
/// painted where the physics board holds them.
pub mod board_scene;
/// The physics catalog over a scene's items that are not a graph: the
/// remote board's physics. (Physics catalog — P3.)
pub mod physics_board;
/// The host's device for the canvas's and the board's repulsion (P5c).
#[cfg(feature = "gpu")]
pub mod physics_device;
#[cfg(feature = "gpu")]
pub use physics_device::{PhysicsDevice, physics_device_for};
/// Compositions beyond a law and its overlays: a weighted mix of force laws
/// and groups. (Dynamics grammar plan, G3.)
pub mod composition;
mod dynamics_inspection;
mod dynamics_record;
pub mod node_billboard;
mod node_tier;
pub use node_tier::{DEFAULT_MAX_DOM_GNODES, DOM_MIN_SIDE_PX, NodeTierStats};
#[cfg(feature = "gpu")]
pub use node_tier::{GpuNodeDevice, GpuNodeTarget, gpu_node_device_for};
mod node_presentation;
mod projection_marks;
pub mod relationship_topology;
pub use dynamics_inspection::{
    DynamicsInspection, DynamicsSubject, DynamicsTarget, DynamicsTopologyMode,
    DynamicsTopologyOrigin, DynamicsTopologyRow, MemberDynamics,
};
pub mod dynamics_recipe;
/// The dynamics spec over this catalog: seiche's portable spec, with the
/// laws and overlays as its presets. (Dynamics grammar plan, G4a.)
pub mod dynamics_spec;
mod law_inputs;
/// The physics catalog: the laws a graph can move under, the overlays composed
/// onto them, and the named profiles. (Physics catalog — P1.)
pub mod physics_catalog;
mod physics_view;
mod projection_backdrops;
#[cfg(feature = "physics-engine")]
pub mod projection_dynamics;
/// Schedules of compositions, each stage to its stop, with captures taken by
/// role. (Dynamics grammar plan, G3.)
pub mod schedule;
pub use board_relations::BoardRelation;
pub use board_scene::{
    BoardBackdrop, BoardCard, BoardFit, BoardFootprint, BoardRect, BoardScene, BoardText,
    BoardTransform, backdrop_color,
};
pub use composition::{CompositionRefusal, GroupSource, PhysicsComposition, PhysicsGrouping};
pub use dynamics_record::DynamicsReport;
pub use physics_board::{BoardItem, PhysicsBoard};
pub use physics_catalog::{
    CANVAS_PHYSICS_DEPTH_SOURCES, CANVAS_PHYSICS_KIND_SOURCES, CANVAS_PHYSICS_LAWS,
    CANVAS_PHYSICS_MASS_SOURCES, CANVAS_PHYSICS_OVERLAYS, CANVAS_PHYSICS_PROFILES, LayoutStats,
    OverlayRefusal, PhysicsDepthSource, PhysicsKindSource, PhysicsLaw, PhysicsMassSource,
    PhysicsOverlay, PhysicsProfile,
};
pub use physics_view::PhysicsChoice;
/// The channel registry: every source the laws, overlays and slots read, by
/// id. (Dynamics grammar plan, G2.)
pub mod channels;
/// The Meaning channel: what the nodes say, as one snapshot. (G2.)
#[cfg(feature = "meaning")]
pub mod meaning;
/// A sentence model on the host's own device for the Meaning channel.
#[cfg(feature = "meaning-gpu")]
pub mod meaning_device;
#[cfg(feature = "meaning")]
mod meaning_job;
#[cfg(feature = "meaning")]
mod meaning_lane;
/// Without the `meaning` feature: no channel, so Meaning groups fall back to site.
#[cfg(not(feature = "meaning"))]
mod meaning_off;
#[cfg(not(feature = "meaning"))]
use meaning_off as meaning;
/// The Meaning channel's sentence model, pinned: model, revision, licence,
/// pooling, prefix and hashes (F56, F58).
#[cfg(feature = "meaning-gpu")]
pub mod meaning_model;
pub use channels::{Channel, ChannelFamily, ChannelValues};
#[cfg(feature = "meaning")]
pub use meaning::{
    Embedded, LexicalMeaning, MeaningBackend, MeaningEngine, MeaningParams, MeaningSnapshot,
    ProviderMeaning,
};
pub use schedule::{CAPTURED_ARRANGEMENT, PhysicsStage, StageStop};

/// Force-directed settle length (frames) after a (re)seed, ~6s at 60fps.
const SETTLE_TICKS: u32 = 360;
/// A gentle re-separation burst (~1.5s at 60fps) after node colliders resize, so
/// neighbors ease away from a grown node without a full re-layout. (P0/P5 collider.)
const SIZE_RESETTLE_TICKS: u32 = 90;
/// The five face-size presets (px) the on-graph size editor steps between — the notch
/// points of the object-card resize control. The default (36) is tier 1 (0-indexed), so
/// an un-sized node reads as the second notch; the ends span dense-small to big-hub, inside
/// the `set_node_size` 16..160 clamp. (Node-rep — size tiers.)
pub const SIZE_TIERS: [f32; 5] = [24.0, 36.0, 56.0, 84.0, 120.0];
/// Per-tick timestep handed to the seiche simulation: seiche's own constant,
/// re-exported so `crate::canvas::TICK_DT` keeps resolving canvas-wide.
pub use seiche::TICK_DT;
/// The byte transport a canvas whose physics runs in a Web Worker is given
/// ([`Canvas::with_graph_remote`]).
pub use seiche::Transport as PhysicsTransport;
/// A transport with no far side, for a build without the engine whose page
/// cannot start a Worker: the backend fails closed and the layout stays seeded.
pub use seiche_bridge::UnavailableTransport;
/// Minimum structural-Jaccard similarity for a pair to enter the affinity force. Prunes the
/// long tail of weakly-similar pairs so the force list stays lean and only meaningful clusters
/// pull. (Graph signals — P4.)
const AFFINITY_MIN_SIMILARITY: f32 = 0.1;
/// The normalized betweenness at or above which a node counts as a bridge (the bridge rings and
/// the gloss's bridge emphasis). (Graph signals — bridges.)
const BRIDGE_THRESHOLD: f32 = 0.5;
/// Gloss ring radii as multiples of the gloss swatch's node size, and the cluster-halo alpha. The
/// bridge ring is larger so it reads outside a cluster halo when a broker sits in a community.
/// (Graph signals — P6b, gloss overlays.)
const GLOSS_CLUSTER_RING_FACTOR: f32 = 1.7;
const GLOSS_BRIDGE_RING_FACTOR: f32 = 2.5;
const GLOSS_CLUSTER_RING_ALPHA: f32 = 0.9;
/// The bold near-white the gloss bridge ring wears (matches the main-view bridge ring's intent).
const GLOSS_BRIDGE_RING_RGBA: [f32; 4] = [0.95, 0.96, 1.0, 0.92];
/// Pixels per wheel line-notch (the host scales `LineDelta` by this before
/// calling [`Canvas::wheel`]; `wheel` divides back out to recover notches for zoom).
pub const WHEEL_PAN_SCALE: f32 = 40.0;
/// Zoom multiplier per wheel notch under Ctrl.
const ZOOM_STEP: f32 = 1.15;
/// Pan-inertia decay per frame (lower = stops sooner).
const PAN_DECAY: f32 = 0.85;
/// Following the layout eases the camera toward fit-to-content with this time
/// constant (seconds): about 63% of the way in one, 95% in three.
const FOLLOW_EASE_SECONDS: f32 = 0.25;
/// Clamp for the camera zoom.
const MIN_ZOOM: f32 = 0.1;
const MAX_ZOOM: f32 = 8.0;
/// Screen-px the pointer may move before a press counts as a drag, not a click.
const CLICK_SLOP: f32 = 4.0;
/// Orbit-drag sensitivity: yaw radians per screen-px of horizontal Alt+drag (a ~30px drag ≈ the
/// `q`/`e` keystep). (Isometric camera — orbit gesture.)
const ORBIT_YAW_PER_PX: f32 = 0.005;
/// Orbit-drag sensitivity: tilt change per screen-px of vertical Alt+drag (`set_tilt` clamps).
const ORBIT_TILT_PER_PX: f32 = 0.004;
/// Screen-px pick radius around an edge segment for `edge_hit_test`.
const EDGE_PICK_TOL: f32 = 6.0;
/// Node box half-extent (px) — matches the underlay's default node rect, so each
/// DOM child sits centered on the same world position.
const NODE_HALF: f32 = 18.0;
/// The face-content inset: an icon or derived mark occupies this fraction of the body so the
/// node's accent (activation state, selection-wins amber) reads as a frame around it. A
/// cover-fit face remains available as `Face::Sprite`; this knob is a design
/// setting candidate (status-communication design space, 2026-07-09: inset
/// frame now; caption chip / hover ring / status card tracked as alternatives).
const FACE_INSET: f32 = 0.72;

/// An in-progress left-button interaction on a node: a click until the pointer
/// passes [`CLICK_SLOP`], then a drag that pins the node to the cursor.
#[derive(Clone, Copy)]
struct Drag {
    node: NodeKey,
    /// Press position in screen px (the click/drag-slop origin).
    press: (f32, f32),
    /// Set once the pointer has moved past the slop — a real drag. Its release
    /// follows the node's arrangement role (`Canvas::release_dragged`).
    moved: bool,
}

/// An in-progress left press on empty canvas: a click until the pointer passes
/// [`CLICK_SLOP`], then a pan that carries the middle-drag's momentum
/// (Scenograph editor plan, SE23).
#[derive(Clone, Copy)]
struct EmptyPress {
    /// Press position in screen px (the click/pan-slop origin).
    press: (f32, f32),
    /// The cursor at the last pan step.
    last: (f32, f32),
    /// Set once the pointer has moved past the slop: a pan.
    panning: bool,
}

/// A right click the canvas did not use, for the host to answer with its
/// context menu (SE26): where it landed, and the node under it, if any.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContextRequest {
    /// Screen px.
    pub at: (f32, f32),
    pub node: Option<uuid::Uuid>,
}

/// The reversible, view-local portion of a fold action. Graph nodes, relation
/// cells, and physics positions deliberately do not participate.
#[derive(Clone)]
struct FoldViewState {
    folds: Vec<incipit::curation::FoldRecord>,
    selected: HashSet<NodeKey>,
    selected_links: HashSet<LinkKey>,
    selected_link_appearances: HashMap<LinkKey, (NodeKey, NodeKey)>,
}

/// A host's rule for the pair gesture: whether one held statement may be
/// withdrawn. Installed with [`Canvas::set_withdraw_policy`].
pub type WithdrawPolicy = Box<dyn Fn(&mere::model::SemanticStatement) -> bool + Send + Sync>;

/// The canvas content-root: the graph, its physics, the camera, and the abs-pos
/// node-children pool. Window-agnostic — see the module docs.
pub struct Canvas {
    /// Refusal from the most recent paint translation, if any.
    last_translation_error: Option<paint_list_render::TranslationError>,
    graph: Graph,
    /// Stable opaque keys exposed to accessibility producers. Graph node slots
    /// can be reused after removal, so reader actions must name member identity
    /// rather than a current NodeKey index.
    described_keys: reader::DescribedKeyRegistry,
    /// Last reconciled memberships for runtime caches. The kernel authors the
    /// witnesses; this receiver neither mints nor persists them.
    cache_memberships: HashMap<NodeKey, (uuid::Uuid, kernel::graph::SurfaceNodeLifetime)>,
    /// This Canvas owner, kept alive by captured host results. Ordinary graph
    /// edits do not replace it; a second Canvas can never admit its results.
    result_owner: Arc<()>,
    /// The force-directed layout backend — in-thread (tests / wasm) or an
    /// off-thread armillary actor (native always-offload). The canvas never reads
    /// it directly; it feeds positions into `view` each frame.
    physics: Physics,
    /// The host's device, when the repulsion is staged on it (P5c).
    #[cfg(feature = "gpu")]
    physics_device: Option<PhysicsDevice>,
    frame_timestamp: Option<std::time::Duration>,
    elapsed_step: Option<ElapsedStepReport>,
    /// Whether the layout physics is paused (the user froze the graph with Space /
    /// the pause button). While paused the sim is halted and settle requests are
    /// suppressed, so the graph holds still through mutations until resumed.
    physics_paused: bool,
    /// The rapier-free read model the frame loop and input handlers read from —
    /// positions, node/edge picks, cull. Refreshed from `sim` each frame (and on
    /// every structural / seed change). This is the seam that lets `sim` move to
    /// an off-thread physics actor (P6): swap the snapshot source feeding this
    /// view, and the read sites here are untouched.
    view: LayoutView,
    /// The pre-materialized node-children pool: a retained Livery/Buckram
    /// document with one `.gnode` per node under a `.stage` container. Per-frame
    /// transform/class mutations stay inside this session, so paint and layout
    /// identity survive between frames.
    node_document: LiveryDocument<ScriptedDom>,
    /// node → its `.gnode` element in the retained document.
    gnode_of: HashMap<NodeKey, DomNodeId>,
    /// The `.stage` container element (carries the camera transform).
    stage_node: DomNodeId,
    /// The `.stage` inline style: identity, plus the theme's caption ink
    /// (`theme.rs`).
    stage_style: String,
    camera: Camera,
    style: ScenePaintStyle,
    /// The content-surface backdrop color (themed; the host pushes it via
    /// [`set_palette`](Self::set_palette)). Defaults to the dark slate.
    backdrop: ColorF,
    content_backdrop: bool,
    content_backdrop_scale: f32,
    wash: backdrop_paint::WashPresentation,
    projection_backdrops: Vec<projection_backdrops::ResolvedBackdrop>,
    /// Producer generation, bumped each rendered frame (positions / camera move).
    generation: u64,
    /// Last cursor position in screen px (zoom anchor + drag origin).
    cursor: (f32, f32),
    /// Inertial pan velocity (px/frame); decays each frame when not dragging.
    pan_velocity: (f32, f32),
    fit_visible_on_next_frame: bool,
    /// Whether the camera follows the layout while physics plays (eases toward
    /// fit-to-content each frame). A pan, zoom or node drag clears it; off by
    /// default.
    follow: bool,
    /// `Some(last_cursor)` while a middle-button pan drag is in progress.
    middle_drag: Option<(f32, f32)>,
    /// `Some(last_cursor)` while an Alt+left-button **orbit** drag is in progress (horizontal =
    /// yaw, vertical = tilt). Sibling to `middle_drag`'s pan. (Isometric camera — orbit gesture.)
    orbit_drag: Option<(f32, f32)>,
    /// An in-progress left-button node click/drag, if any.
    drag: Option<Drag>,
    /// Nodes deliberately held in place by a user command or keyboard nudge.
    /// This is local view curation, never graph truth. Pointer pulls may update
    /// a held node, but only an explicit release returns it to the solver.
    pinned_nodes: HashSet<NodeKey>,
    /// The GPU node tier and its bounded gnode pool (`node_tier.rs`).
    node_tier: node_tier::NodeTier,
    /// The graph grammar's attention and seed (`attention.rs`): view-local,
    /// never graph truth.
    grammar: attention::GrammarState,
    /// Regions the active bounded arrangement draws (`scene_regions.rs`).
    strategy_regions: Vec<crate::ProjectedRegion>,
    /// The person's arrangement of the Mosaic (`mosaic.rs`).
    mosaic: mosaic::MosaicState,
    /// Whether the territory field is drawn beneath the graph (`territory.rs`).
    territory_field: bool,
    /// Whether nodes and links are presented by the graph grammar (`grammar_view.rs`).
    graph_grammar: bool,
    /// Whether the grammar captions every node at rest, not only the ones
    /// that hold attention (`grammar_view.rs`). The label budget and the
    /// overlap check still decide which captions fit.
    grammar_labels_at_rest: bool,
    /// The face node captions shape with, bound to the CSS generics; a host
    /// without system fonts (the web) supplies it or captions shape empty.
    node_font: Option<Vec<u8>>,
    /// The smallest on-screen caption size, px; `None` scales captions with
    /// the camera like their bodies.
    caption_min_px: Option<f32>,
    /// The caption scale last written to the node document.
    caption_scale: f32,
    /// The read-through Identity arrangement the fallback underlay projects,
    /// with the node set (structural key, count) it was built for.
    identity_arrangement: Option<(
        (kernel::graph::GraphInputKey, usize),
        Arc<incipit::forme::Arrangement>,
    )>,
    /// The grammar's category index per node, with the graph keys it was built for.
    grammar_categories: Option<(
        (kernel::graph::GraphInputKey, kernel::graph::GraphInputKey),
        Arc<HashMap<NodeKey, usize>>,
    )>,
    /// The host's rule for what the pair gesture may withdraw (`selection.rs`);
    /// `None` applies the canvas's own default.
    withdraw_policy: Option<WithdrawPolicy>,
    /// The theme's category colours (`grammar_view.rs`); empty uses the canvas's own.
    category_colors: Vec<[u8; 3]>,
    /// An in-progress field move / resize drag, if any. (Field regions.)
    field_drag: Option<fields::FieldDrag>,
    forme_region: Option<FormeRegion>,
    /// Presentation-only subdivisions override, scoped to an exact Forme.
    forme_guides: Option<(uuid::Uuid, bool)>,
    forme_held: HashSet<NodeKey>,
    /// Currently-selected nodes (click selects one; marquee selects many).
    selected: HashSet<NodeKey>,
    /// Canonical link identities selected by stroke hit-testing. Multiple
    /// Resource appearances may share one selected key.
    selected_links: HashSet<LinkKey>,
    /// Display appearance used to open a selected link. This disambiguates
    /// Resource aliases without changing the canonical LinkKey identity.
    selected_link_appearances: HashMap<LinkKey, (NodeKey, NodeKey)>,
    /// Relation cells the user has hidden from the canvas. The relation and its physics
    /// spring persist; this is display-only. Persistence rides view-intent's
    /// `hidden_relations`.
    hidden_edges: HashSet<EdgeCell>,
    /// Closed-link hides use canonical source identity; legacy directed-cell
    /// filters remain separate compatibility state.
    hidden_links: HashSet<LinkKey>,
    /// Exact assertion IDs hidden from this view. This remains narrower than
    /// both canonical-link and selector/cell visibility filters.
    hidden_assertions: HashSet<String>,
    /// View-local responsive rendered paths; never graph or force state.
    link_path_response: responsive_links::LinkPathResponse,
    /// Disposable occurrence controllers supply disclosed endpoint pairs
    /// without minting graph assertions. Ordinary graph canvases use `None`.
    occurrence_edges: Option<Vec<(NodeKey, NodeKey)>>,
    /// The physics view's revision (F178): bumped whenever a hide or show
    /// changes the visible relation cells, so the registry's physics channels
    /// key by it beside the graph's structural revision.
    physics_view_revision: u64,
    /// The field the cursor is over (hover) — drives box-on-interaction: a field's
    /// dashed extent box draws only while it is the active field; the soft disk well
    /// is always shown. `None` when the cursor is over no field. (Field regions.)
    active_field: Option<FieldId>,
    /// Fields the user has hidden from the canvas (the roster's hide toggle). The
    /// field pass skips these; the field and its coupling persist (hiding is
    /// display-only). In-session, mirroring `hidden_edges`. (Field regions.)
    hidden_fields: HashSet<FieldId>,
    /// Per-node activation state the host pushes for node coloring (open / closed
    /// / idle). Resolved to `NodeKey` on set; a node absent here colors as `Idle`.
    node_states: HashMap<NodeKey, NodeState>,
    /// Per-node content silhouette the host pushes for node shaping. Resolved to
    /// `NodeKey` on set; a node absent here draws as `Square` (the default).
    node_shapes: HashMap<NodeKey, NodeShape>,
    /// Per-node **face** overrides (the user's per-node texture choice on the Face axis). A node
    /// absent here derives a face until it has a favicon source, so this holds only explicit
    /// overrides, never the whole graph. Independent of the body (the collider hull).
    node_faces: HashMap<uuid::Uuid, Face>,
    /// Theme-derived colors resolved while decoding pictograph bytes. This can change without
    /// invalidating the deterministic byte cache.
    derived_face_palette: DerivedFacePalette,
    /// Derived IconVG bytes keyed by the whole face name: grammar, seed and drawing versions,
    /// key domain and canonical node address. A version bump therefore misses the cache instead
    /// of serving stale bytes.
    derived_face_cache: HashMap<pictograph::FaceKey, Vec<u8>>,
    /// Per-node face footprint overrides (px). A node absent here takes size-by-degree
    /// (when on) or the uniform default, so this holds only explicit resizes. (P0 resize.)
    node_sizes: HashMap<uuid::Uuid, f32>,
    /// Per-node custom sprite faces: the imported image as a PNG data-URI. A node here
    /// renders with [`Face::Sprite`] (set together via [`set_node_sprite`]); absent means no
    /// sprite. Persisted in the cartography sidecar. (Node body & face — sprite face.)
    node_sprites: HashMap<uuid::Uuid, String>,
    /// Per-node sprite collider hulls: the sprite's opaque region as a convex polygon, in
    /// face-normalized coords ([-0.5, 0.5], scaled to `node_size` at collider time). The host
    /// traces it from the image at import, or the user authors it in the shape editor; a node
    /// with one collides at its hull rather than its silhouette, regardless of its face.
    /// Persisted in the cartography sidecar. (Node body & face — the Body axis.)
    node_sprite_hulls: HashMap<uuid::Uuid, Vec<(f32, f32)>>,
    /// Scene-prop sprite textures, keyed by the opaque handle a [`seiche::SceneBodySpec`] carries:
    /// raw RGBA8 (straight alpha) plus dimensions, the [`PaintCmd::DrawImage`] shape (as favicons
    /// use). A scene prop whose `sprite` handle resolves here paints as a textured billboard instead
    /// of the abstract orb / polygon; unset handles fall back. A registry (persists across scenes,
    /// not cleared on `clear_scene`), populated via [`register_scene_sprite`](Self::register_scene_sprite).
    /// (Physics scenes — scene-prop sprites.)
    scene_sprite_textures: HashMap<String, (Arc<Vec<u8>>, u32, u32)>,
    /// Decoded pixels for the content-addressed images nodes now reference,
    /// keyed by [`kernel::types::ImageRef`] digest.
    ///
    /// After the node-image externalization a node carries a ~40-byte handle,
    /// not bytes, so the paint path cannot read pixels off the node any more.
    /// The host resolves a handle through `pandect::image_store` (that
    /// read is async and store-backed, neither of which belongs in the frame
    /// loop) and registers the decoded RGBA here via
    /// [`register_resolved_image`](Self::register_resolved_image). An
    /// unresolved handle simply does not paint, which is the correct behavior
    /// for a blob that is missing, not yet synced, or swept.
    ///
    /// Byte-bounded LRU: decoded pixels are experience, so only the visible
    /// working set stays resident. Evicted visible digests are requested from
    /// the host again through `pending_image_requests`.
    resolved_images: resolved_image_cache::ResolvedImageCache,
    /// Misses observed by the paint pass, drained by the host after a frame.
    pending_image_requests: BTreeMap<[u8; 32], kernel::types::ImageRef>,
    /// Digests already handed to the host. Keeps an absent or undecodable blob
    /// from producing an I/O request every frame. LRU eviction removes a digest
    /// from this set so it can be resolved again when visible.
    requested_images: HashSet<[u8; 32]>,
    /// An optional ambient-sim backdrop (a non-rapier sim painted behind the graph for atmosphere):
    /// any [`AmbientSim`] (Game of Life, n-body drift, particle-life), advanced + painted as the
    /// bottom layer each [`frame`](Self::frame). `None` until one is loaded. (Physics scenes P5.)
    ambient: Option<Box<dyn AmbientSim>>,
    /// The base colour (tincture) the active ambient backdrop is painted in. Set from the sim's
    /// default on load; overridable via [`set_ambient_tincture`](Self::set_ambient_tincture). (P5.)
    ambient_tincture: Tincture,
    /// Per-node physical **material** overrides (restitution / friction / density) on the Body
    /// axis. A node absent here takes the default [`seiche::NodeMaterial`] (the spawn values), so
    /// this holds only deliberate overrides. Pushed to physics and persisted in the cartography
    /// sidecar. (Node body & face — material.)
    node_materials: HashMap<uuid::Uuid, seiche::NodeMaterial>,
    /// Scene toggle: when on, a node's face grows with its undirected degree (capped),
    /// so the spatial map reads connection weight at a glance. Default off (uniform).
    /// (P0 resize — size-by-degree.)
    size_by_degree: bool,
    /// Scene toggle: when on, a node's face grows with its **importance signal** (the
    /// graph-signals layer — degree-based now, betweenness later), normalized so the most
    /// important node hits the cap. The signal-driven size channel; wins over size-by-degree,
    /// loses to a manual override. Default off. (Graph signals — importance encoding.)
    size_by_importance: bool,
    /// Scene toggle: when on, a node's face grows with how **recently** it was visited, so the
    /// newest content reads largest and what you left behind shrinks (the brand's "age shrinks
    /// what you leave behind"; the meristem reading of the spiral). Normalized across the graph so
    /// the freshest node hits the cap. Loses to a manual override and to size-by-importance; wins
    /// over size-by-degree. Default off. (Projection proofs — P3, recency.)
    size_by_recency: bool,
    /// Which metric [`size_by_importance`](Self::size_by_importance) reads: degree (cheap default)
    /// or betweenness (structural brokerage). A per-scene choice. (Graph signals — importance metric.)
    importance_metric: crate::signals::ImportanceMetric,
    /// The channel registry: every graph fact an arrangement, a law or an overlay reads — the
    /// Louvain partition, the bridges, structural affinity, importance per metric, the recency
    /// and enumeration orders, sites, spectral coordinates, rings and degree weights — each
    /// computed once per key, the kernel's revisions among them. Reset with the graph.
    /// (Dynamics grammar plan, G2b; F38, F53.)
    pub(crate) channels: crate::signals::ChannelRegistry,
    /// The inputs the active analytic layout was last computed for: strategy id, structural graph
    /// revision, URL-authority grouping revision, Canvas footprint revision, viewport, and focus. The
    /// host gates its per-frame `project_canvas_strategy` call on these via
    /// [`needs_strategy_recompute`](Self::needs_strategy_recompute), so an unchanged analytic layout
    /// is computed once per real dependency change. `focus` is only recorded for focus-driven
    /// strategies (radial). Reset when the strategy changes. (Arrangements — the layout cache.)
    last_strategy_inputs: Option<(String, u64, u64, u64, u32, u32, Option<NodeKey>)>,
    /// Recheck exact visible inputs once per graph revision; steady frames reuse the stamp.
    strategy_graph_memo: std::sync::Mutex<Option<strategy_inputs::StrategyGraphMemo>>,
    /// Monotonic generation for the Canvas-resolved geometry that analytic layouts consume through
    /// [`strategy_extents`](Self::strategy_extents). This stays local because explicit sizes and
    /// size channels are view state, not graph truth.
    strategy_footprint_revision: u64,
    /// The resolved square face side for each node at the last geometry push. Collider refreshes
    /// also happen after harmless content work, so this lets the dependency revision advance only
    /// when the analytic extent input actually changed.
    strategy_footprints: HashMap<NodeKey, f32>,
    /// Scene toggle: when on, each node wears a halo in the colour of its Louvain community, so the
    /// partition reads as spatial clusters under any layout. Reads the registry's partition, the
    /// one the cluster-kanban strategy uses. Default off. (Graph signals — community to a ring.)
    show_community_rings: bool,
    /// The host's off-thread wake (it pokes the on-demand render loop when a worker result lands),
    /// captured from [`offload_physics`](Self::offload_physics). `Some` means we are native +
    /// offloaded, which is exactly when the community lane runs off-thread; `None` (wasm / tests /
    /// physics not offloaded) means community computes inline. (Graph signals — the background lane.)
    offthread_wake: Option<armillary::Wake>,
    /// The off-thread community worker, spawned lazily the first time community is needed while
    /// [`offthread_wake`](Self::offthread_wake) is set. `None` = computing inline. (Graph signals.)
    community_actor: Option<community_lane::CommunityActor>,
    /// Scene toggle: when on, the structural **bridge** nodes (high-betweenness brokers) wear a bold
    /// ring, so the graph's key connectors stand out. Default off. (Graph signals — bridges.)
    show_bridge_rings: bool,
    /// Which notion of "critical connector" the bridge ring highlights: betweenness brokers (default)
    /// or articulation points (cut vertices). The registry keys its bridge set by it, so a change
    /// recomputes under the new metric. (Graph signals — bridges / articulation points.)
    bridge_metric: crate::signals::BridgeMetric,
    /// Scene toggle: when on, a pairwise **affinity force** (a weighted, attract-only seiche spring
    /// over structural-Jaccard similarity) runs on top of the force-directed layout, drawing
    /// structurally-similar nodes into tight clusters ("cluster by affinity"). Default off; only
    /// visible under force-directed (an analytic strategy overrides the physics snapshot).
    /// (Graph signals — P4, the affinity force.)
    cluster_by_affinity: bool,
    /// The graph revision the affinity force currently installed in the sim was built from, or
    /// `None` when no force is installed. Lets [`sync_affinity_force`](Self::sync_affinity_force)
    /// rebuild the force only when the signal actually changed (or the toggle flips), not per frame.
    /// (Graph signals — P4.)
    installed_affinity_revision: Option<kernel::graph::GraphInputKey>,
    /// A host-injected **content-affinity** signal (semantic similarity from node embeddings),
    /// superseding the internal structural-Jaccard one while `Some`. `None` = use structural. The
    /// host owns the embedding provider (burn stays out of the canvas) and re-injects on node-content
    /// change; the canvas installs it under the `cluster_by_affinity` toggle. `Some(empty)` is
    /// authoritative-but-inert (clusters found nothing). (burn brief Lane 5 — P4, content source.)
    content_affinity: Option<Vec<(NodeKey, NodeKey, f32)>>,
    /// Set when the host injects a fresh content signal; drives a single (re)install on the next
    /// frame. The content signal is host-fresh (it tracks node *content*), so it is dirty-gated
    /// rather than graph-revision-gated like the structural one. (burn brief Lane 5 — P4.)
    content_affinity_dirty: bool,
    /// Whether *any* affinity force is currently installed in the sim (structural or content), so
    /// the toggle-off branch clears exactly once regardless of which source was live. (Graph
    /// signals — P4.)
    affinity_force_installed: bool,
    /// How the structural and content affinity signals combine ([`AffinityBlend`]). Default
    /// [`Blend`](AffinityBlend::Blend) — a noisy-OR of the two, degrading to structural alone when
    /// no content is injected. (burn brief Lane 5 — P6, blended affinity.)
    affinity_blend: AffinityBlend,
    /// The gloss swatch's own layout strategy id, or `None` to mirror the main view (a minimap).
    /// `Some` makes the gloss an independent lens (e.g. spectral while the main view is force-
    /// directed). (Graph signals — P6, the independent gloss projection.)
    gloss_strategy: Option<String>,
    /// The gloss lens's cached positions + the `(strategy, graph revision, width, height, community
    /// rings, bridge rings)` they were computed for, so the host recomputes the gloss arrangement
    /// only on a real change, not per frame (the gloss may use an expensive layout like spectral).
    /// The two ring-toggle booleans are part of the key because the gloss's overlays
    /// ([`gloss_overlays`](Self::gloss_overlays)) ride the same cached projection (P6b): flipping a
    /// ring toggle changes which overlays the lens carries, so it must re-fetch (rare, so paying a
    /// spectral recompute on a ring toggle is fine). (Graph signals — P6.)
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
    /// The gloss lens's signal overlays (community halos + bridge emphasis), captured from the same
    /// `project_canvas_lens` projection as [`gloss_positions`](Self::gloss_positions) — the overlay
    /// pipe's first consumer. [`gloss_geometry`](Self::gloss_geometry) resolves them into rings at
    /// the lens's own positions, so a second lens shows the clusters/brokers under its own layout.
    /// (Graph signals — P6b, the overlay pipe.)
    gloss_overlays: Vec<crate::signals::Overlay>,
    /// Gloss scope: when on, the gloss lens shows only the current **selection** (+ its induced
    /// edges + the halos over selected members), cropped + auto-refit so the swatch zooms to it. A
    /// render-time filter on the whole-graph lens — it costs nothing extra and needs no recompute, so
    /// changing the selection re-crops live. Empty selection falls back to the whole graph. (Graph
    /// signals — P6c, the independent gloss scope.)
    gloss_scope_selection: bool,
    /// Gloss encoding: when on, the gloss lens sizes each node by the **importance** signal (the same
    /// `node_importance` the main view's size-by-importance reads), independent of the main view's own
    /// sizing. A render-time factor; the importance cache is ensured fresh in `frame`. (Graph signals
    /// — P6c, the independent gloss encoding.)
    gloss_size_by_importance: bool,
    /// Revision-gated memo of the collapsed, multiplicity-weighted edge topology (the kernel-query
    /// memo, cache generalization **C**): `dedup_edges_weighted` walks every `relations()` row, and
    /// the gloss redraws every frame, so without this it re-dedups the whole graph each frame. `frame`
    /// refreshes it once per structural change; [`gloss_geometry`](Self::gloss_geometry) reads it,
    /// falling back to a fresh compute when stale (a direct call before the first frame). (Graph
    /// signals — query memos, C.)
    weighted_edges_cache: Option<(kernel::graph::GraphInputKey, Vec<(NodeKey, NodeKey, u32)>)>,
    /// How many times [`refresh_weighted_edges`](Self::refresh_weighted_edges) actually recomputed
    /// (test introspection for the memo: a static frame must not bump it).
    weighted_edges_rebuilds: u64,
    /// Scene toggle: when on, a node floats above the ground by its undirected degree
    /// (hubs highest), with a stem to its ground anchor — the isometric "fake height".
    /// Purely visual (the seiche body does not move). Default off. (Isometric camera P3.)
    height_by_degree: bool,
    /// `Some(press_origin)` (screen px) while a right-drag marquee is in
    /// progress (SE23).
    marquee: Option<(f32, f32)>,
    /// A left press on empty canvas, a click or a pan (SE23).
    empty_press: Option<EmptyPress>,
    /// A left click on the loop geometry of a self-link, which sits over the
    /// node's pick region and therefore needs its own press target.
    self_link_press: Option<(LinkAppearance, (f32, f32))>,
    /// A right click waiting for the host's context menu (SE26).
    context_request: Option<ContextRequest>,
    /// Whether Ctrl is held (gates wheel-zoom vs wheel-pan).
    ctrl: bool,
    /// Whether Shift is held (a node click adds to / toggles the selection rather
    /// than replacing it — multi-select).
    shift: bool,
    /// Whether Alt is held (a left-drag orbits the camera instead of picking / marqueeing).
    /// (Isometric camera — orbit gesture.)
    alt: bool,
    /// The current viewport (px), updated by [`frame`](Canvas::frame) /
    /// [`resize`](Canvas::resize); used by `world_viewport` (cull) + `recenter`.
    view_w: u32,
    view_h: u32,
    /// The pane's active layout strategy (a cartography adapter `projection_id`, e.g.
    /// `"phyllotaxis.default"`), or `None` for the default force-directed (seiche) layout.
    /// Persisted per pane via view-intent; the host pushes positions for it via
    /// [`apply_strategy_positions`](Canvas::apply_strategy_positions). (Layout picker.)
    active_strategy: Option<String>,
    /// Stored positions for the active arrangement, which its roles read and
    /// explicit restoration returns to. Pausing physics does not replace them.
    strategy_positions: Option<Vec<(NodeKey, PortablePoint)>>,
    /// The visible placement frozen by pause, independent of the stored arrangement.
    /// Reapplied after actor snapshots so a late update cannot undo a pause.
    paused_positions: Option<Vec<(NodeKey, PortablePoint)>>,
    /// The persisted product-free score that drove the current analytic view.
    /// This is view state, not graph truth. (Projection proofs — P3.)
    projection_score: Option<sceno::Score>,
    /// The score's representation request rebound from opaque `mere.graph`
    /// sources to this Canvas's node keys. Kept beside the portable score so
    /// the frame loop does not scan every score item for every painted node.
    /// The value changes the face treatment only; footprint remains the one
    /// geometry authority for layout, collision, picking, and paint bounds.
    /// (Projection proofs — P3b renderer consumption.)
    projection_representations: HashMap<NodeKey, sceno::Representation>,
    projection_marks: HashMap<NodeKey, scenograph::presentation::NodeMark>,
    graph_view_epoch: u64,
    node_rule_representations: HashMap<uuid::Uuid, sceno::Representation>,
    node_rule_marks: HashMap<uuid::Uuid, scenograph::presentation::NodeMark>,
    /// The roles the active arrangement's positions play once physics runs
    /// (seeded, anchored, pinned), the anchored return's stiffness, and the
    /// latest settle. (Dynamics grammar plan, G7.)
    roles: roles::ArrangementRoles,
    /// The physics **law** the graph moves under — which dynamics, not how
    /// tuned (see [`physics_catalog`]). Springs is the force-directed default
    /// the canvas has always run. (Physics catalog — P1.)
    physics_law: PhysicsLaw,
    /// The **overlays** composed onto the law, in the order they run after it.
    /// (Physics catalog — P1.)
    physics_overlays: Vec<PhysicsOverlay>,
    /// Where the Kinds law reads a node's kind from (site, cluster, degree) —
    /// the host's choice per scene. (Physics catalog — P1.)
    physics_kind_source: PhysicsKindSource,
    /// Where Group pull reads its groups from: any kind channel, site by
    /// default. (Dynamics grammar plan, G2.)
    physics_group_source: PhysicsKindSource,
    /// The Meaning channel's engine, snapshot and lane. (G2.)
    meaning: meaning::MeaningState,
    /// Where Orbit's masses and the hub overlays' weights come from (degree,
    /// PageRank). (Physics catalog — P1b.)
    physics_mass_source: PhysicsMassSource,
    /// Where the Depth overlay reads a node's depth from (roots, layers, the
    /// focus). (Physics catalog — P1b.)
    physics_depth_source: PhysicsDepthSource,
    /// A composition the law slot runs instead of the law: a weighted mix of
    /// force laws, or groups. `None` runs the law. (Dynamics grammar plan, G3.)
    physics_composition: Option<composition::PhysicsComposition>,
    /// A schedule of compositions under way, if any. (Dynamics grammar plan, G3.)
    schedule: Option<schedule::ScheduleRun>,
    /// What the dynamics record carries beyond what the canvas runs: the
    /// seed, bars, damping, the target's arrangement and an authored
    /// schedule. (Dynamics grammar plan, G4b1, F146.)
    dynamics: dynamics_record::DynamicsRecord,
    /// How many times the law + overlay force set was rebuilt. Test only.
    #[cfg(test)]
    law_rebuilds: usize,
    /// A restored score's `(strategy id, visible graph stamp, URL-authority revision, footprint revision)`
    /// claim on the layout.
    /// [`restore_projection_score`](Self::restore_projection_score) buffers the
    /// score's own positions; without this the host's very next
    /// [`needs_strategy_recompute`](Self::needs_strategy_recompute) would report
    /// stale (the cache is empty after a restore) and recompute the arrangement
    /// from scratch, discarding the restored score before it ever painted.
    /// Cleared once the graph actually changes, the user picks a strategy, or a
    /// recompute is recorded. (Projection proofs — P3 score restore.)
    restored_score_hold: Option<(String, u64, u64, u64)>,
    /// The pane's "scope" lens: when `Some`, the canvas renders only these nodes (a
    /// curated subset), projecting through a curated forme arrangement instead of the
    /// full Identity one. `None` shows the whole graph. (Curated canvas.)
    scope: Option<Vec<NodeKey>>,
    /// The authored stable-ID roster behind an exact scope. A host that scopes to
    /// an authored roster keeps members that are not resident, and an empty
    /// roster stays empty rather than clearing to Show all. `scope` is
    /// re-resolved from this whenever the graph is replaced. Any other scope
    /// change, and [`Canvas::clear_scope`], drops it.
    exact_scope: Option<std::collections::BTreeSet<uuid::Uuid>>,
    /// The view-local folds, never sharing a member, each drawn as its
    /// stand-in: a summary body or a member with "+N". Their members stay in
    /// the source graph and the physics layout; only this Canvas projection
    /// replaces them visually. (Graph view curation C3; mer3ly site plan,
    /// Rulings 165 and 166.)
    folds: Vec<incipit::curation::FoldRecord>,
    /// A pending stand-in click (a summary body or a badge). Keeping this
    /// separate from node dragging lets a click expand the fold without ever
    /// making the synthetic summary a source-graph node.
    fold_press: Option<(incipit::curation::FoldId, (f32, f32))>,
    /// The "+N" badge elements in the node document, made as folds need
    /// them and reused; each with its text node and the text it shows.
    fold_badge_nodes: Vec<(DomNodeId, DomNodeId, String)>,
    /// Fold/expand curation history. This stays local to one Canvas and is
    /// discarded on a graph switch, just like selection and other view state.
    fold_undo: Vec<FoldViewState>,
    fold_redo: Vec<FoldViewState>,
    /// When set, the scene omits the on-screen gnode + face layers: the host renders
    /// those gnodes as DOM elements in the shell document instead (the focused canvas only;
    /// secondary panes keep their in-scene gnodes). Edges + demoted dots stay as the underlay.
    /// A gnode is the node's rendered body either way — a Scene layer here, a chrome DOM
    /// element there — never the node's referenced document. (Canvas-as-element — Phase 2.)
    render_gnodes_as_dom: bool,
}

impl Default for Canvas {
    fn default() -> Self {
        Self::new()
    }
}

mod actions;
pub(crate) mod at_rest;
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
mod source_time;
mod strategy;
mod strategy_inputs;
mod suggestions;
pub mod territory;
mod view;

pub use actions::{
    AdvertisedAction, ArrangementAction, DRAG_INTENT, DRAG_SCHEMA, IntentEffect, IntentReference,
    PIN_INTENT, PIN_SCHEMA, PermittedActions,
};
pub use at_rest::{HOME_FRAMES, SETTLE_SPEED_FLOOR};
pub use reader::{CanvasDescription, DESCRIBED_ITEMS, DescribedItem};
pub use roles::{SETTLED_ARRANGEMENT, StopReturn};
pub use seiche::{Axes, DEFAULT_ANCHOR_STIFFNESS, Role, RoleTable};
pub use source_time::{SourceTimeCanvas, SourceTimeSelection};

#[cfg(test)]
pub(crate) mod tests;
