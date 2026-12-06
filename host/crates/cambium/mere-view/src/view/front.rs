// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

//! The front graph, mounted on a disclosed projection. The graph here is a
//! display copy. The navigator has no endpoint, save callback or edit command.
//! With a [`GraphSource`] the canvas holds the session's own graph, opened on
//! its saved scene or placed by the chosen arrangement; without one it holds a
//! scratch graph built from the host's list.
use super::*;
use cartography::canvas::{Canvas, PointerButton, gestures};
use kernel::geometry::PortablePoint;
use kernel::graph::{
    Graph, RelationClaim,
    apply::{add_node, assert_relation},
};
use crate::source::{GraphSource, SAVED_SCENE_LAYOUT};
use std::cell::RefCell;
use uuid::Uuid;

type Swatch = GraphCanvasSwatch<String, MereNodeKind>;

#[derive(Default)]
pub(super) struct Front {
    mounted: RefCell<Option<Box<Mounted>>>,
    resume: RefCell<Option<Place>>,
}

#[derive(Debug, Clone, PartialEq)]
struct Place {
    scope: (Option<Uuid>, Option<SessionId>, String),
    camera: cartography::canvas::CameraView,
    selected: Option<String>,
    size: (u32, u32),
    tier: u32,
    layout: String,
}

impl Front {
    fn place(&self) -> Option<Place> {
        self.mounted
            .borrow()
            .as_ref()
            .map(|m| Place {
                scope: m.scope.clone(),
                camera: m.canvas.camera(),
                selected: m.selected.clone(),
                size: m.size,
                tier: m.tier,
                layout: m.layout.clone(),
            })
            .or_else(|| self.resume.borrow().clone())
    }
}

struct Mounted {
    canvas: Canvas,
    nodes: Vec<GraphCanvasNode<String, MereNodeKind>>,
    edges: Vec<GraphCanvasRelation<String>>,
    ids: Vec<Uuid>,
    scope: (Option<Uuid>, Option<SessionId>, String),
    layout: String,
    size: (u32, u32),
    tier: u32,
    source: Option<GraphSource>,
    physics: bool,
    picture: Option<std::sync::Arc<Vec<sprigging::PaintCmd>>>,
    accent: Option<[f32; 4]>,
    selected: Option<String>,
}

impl std::fmt::Debug for Front {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Front")
            .field(&self.mounted.borrow().as_ref().map(|m| m.canvas.camera()))
            .finish()
    }
}
impl Clone for Front {
    fn clone(&self) -> Self {
        Self {
            mounted: Default::default(),
            resume: RefCell::new(self.place()),
        }
    }
}
impl PartialEq for Front {
    fn eq(&self, other: &Self) -> bool {
        self.place() == other.place()
    }
}

impl Mounted {
    fn new(
        s: &Swatch,
        scope: (Option<Uuid>, Option<SessionId>, String),
        (layout, physics): (&str, bool),
        tier: u32,
        catalog: (usize, usize),
        source: Option<&GraphSource>,
    ) -> Self {
        let (canvas, ids, scene) = match source {
            Some(source) => Self::hydrate(s, source, layout, catalog),
            None => (Self::scratch(s, layout, catalog), Vec::new(), false),
        };
        let ids = if source.is_some() {
            ids
        } else {
            s.graph.nodes[..catalog.0].iter().map(|n| node_id(&n.id)).collect()
        };
        let mut mounted = Self {
            canvas,
            nodes: s.graph.nodes[..catalog.0].to_vec(),
            edges: s.relations[..catalog.1].to_vec(),
            ids,
            scope,
            layout: layout.into(),
            size: (s.width, s.height),
            tier,
            source: source.cloned(),
            physics,
            picture: None,
            accent: None,
            selected: None,
        };
        // Physics runs only when the host turns it on; a saved scene that
        // paused it stays paused.
        let paused = mounted.canvas.physics_paused();
        mounted.canvas.set_physics_paused(!physics || (scene && paused));
        // A saved scene keeps its own camera unless the tier would cover it.
        if !scene || tier > 0 {
            mounted.fit();
        }
        mounted
    }

    /// The session's own graph, on its saved scene when the layout asks for
    /// it and it opens, else placed by the arrangement. True when the scene
    /// was applied.
    fn hydrate(
        s: &Swatch,
        source: &GraphSource,
        layout: &str,
        catalog: (usize, usize),
    ) -> (Canvas, Vec<Uuid>, bool) {
        let mut canvas = Canvas::with_graph((*source.graph).clone());
        let (w, h) = (s.width.max(1), s.height.max(1));
        canvas.resize(w, h);
        let scene = layout == SAVED_SCENE_LAYOUT
            && canvas
                .open_saved_scene(source.graph.facets(), source.container, Some((w, h)))
                .applied;
        if scene {
            canvas.prime_restored_layout(w, h);
        } else {
            let arrangement = if layout == SAVED_SCENE_LAYOUT {
                crate::DEFAULT_LAYOUT
            } else {
                layout
            };
            canvas.set_layout_strategy(Some(arrangement.to_owned()));
            canvas.drive_layout_strategy(w, h);
        }
        canvas.apply_strategy_to_view();
        let ids = s.graph.nodes[..catalog.0]
            .iter()
            .map(|n| node_id(&n.id))
            .collect();
        (canvas, ids, scene)
    }

    /// A scratch graph from the host's list, placed where the view laid it.
    fn scratch(s: &Swatch, layout: &str, catalog: (usize, usize)) -> Canvas {
        let mut graph = Graph::new();
        let mut keys = HashMap::new();
        let mut positions = Vec::new();
        let mut ids = Vec::new();
        for (node, (_, (x, y))) in s.graph.nodes[..catalog.0]
            .iter()
            .zip(s.projected_positions())
        {
            let id = node_id(&node.id);
            let p = PortablePoint::new(x, y);
            let key = add_node(&mut graph, Some(id), format!("mere-view:{id}"), p);
            keys.insert(&node.id, key);
            ids.push(id);
            positions.push((key, p));
        }
        for edge in &s.relations[..catalog.1] {
            if let (Some(&a), Some(&b)) = (keys.get(&edge.from), keys.get(&edge.to)) {
                assert_relation(
                    &mut graph,
                    a,
                    b,
                    RelationClaim::with_label(
                        mere::profile::core::ids::REL_HYPERLINK,
                        Some(edge.id.clone()),
                    ),
                );
            }
        }
        let mut canvas = Canvas::with_graph(graph);
        for (id, node) in ids.iter().zip(&s.graph.nodes) {
            canvas.set_node_title_for(*id, node.label.clone());
        }
        canvas.resize(s.width, s.height);
        canvas.set_layout_strategy(Some(layout.to_owned()));
        canvas.apply_strategy_positions(&positions);
        canvas.apply_strategy_to_view();
        let _ = ids;
        canvas
    }
    fn fit(&mut self) {
        let (w, h) = self.size;
        self.canvas.resize(w, h.saturating_sub(self.tier).max(1));
        self.canvas.fit_visible();
        let mut camera = self.canvas.camera();
        camera.offset.1 += self.tier as f32;
        self.canvas.resize(w, h);
        self.canvas.set_camera(camera);
        self.picture = None;
    }
}

/// A node's canvas id: its key when the key is a uuid, as a mere's are.
fn node_id(key: &str) -> Uuid {
    Uuid::parse_str(key).unwrap_or_else(|_| Uuid::new_v5(&Uuid::NAMESPACE_OID, key.as_bytes()))
}

impl Front {
    pub(super) fn project(
        &self,
        s: &mut Swatch,
        model: &MereViewModel,
        layout: &str,
        tier: u32,
        catalog: (usize, usize),
    ) {
        let scope = (
            model.mere_id,
            model.sessions.iter().find(|s| s.attached).map(|s| s.id),
            model.title.clone(),
        );
        let mut slot = self.mounted.borrow_mut();
        if !slot.as_ref().is_some_and(|m| {
            m.scope == scope
                && m.nodes == s.graph.nodes[..catalog.0]
                && m.edges == s.relations[..catalog.1]
                && m.tier == tier
                && m.size == (s.width, s.height)
                && m.layout == layout
                && m.source == model.source
                && m.physics == model.physics
        }) {
            let previous = slot
                .as_ref()
                .map(|m| {
                    (
                        m.scope.clone(),
                        m.layout.clone(),
                        (m.size, m.tier),
                        m.canvas.camera(),
                        m.selected.clone(),
                    )
                })
                .or_else(|| {
                    self.resume
                        .borrow_mut()
                        .take()
                        .map(|p| (p.scope, p.layout, (p.size, p.tier), p.camera, p.selected))
                });
            let mut mounted = Mounted::new(
                s,
                scope,
                (layout, model.physics),
                tier,
                catalog,
                model.source.as_ref(),
            );
            if let Some((scope, layout, size, camera, selected)) = previous
                && scope == mounted.scope
            {
                if size == (mounted.size, mounted.tier) && layout == mounted.layout {
                    mounted.canvas.set_camera(camera);
                }
                if let Some(key) = selected
                    && let Some(index) = mounted.nodes.iter().position(|n| n.id == key)
                {
                    mounted.canvas.select_member(mounted.ids[index]);
                    mounted.selected = Some(key);
                }
            }
            *slot = Some(Box::new(mounted));
        }
        let m = slot.as_mut().unwrap();
        if let Some(key) = s.focus.as_ref()
            && m.selected.as_ref() != Some(key)
            && let Some(index) = m.nodes.iter().position(|node| &node.id == key)
        {
            m.canvas.select_member(m.ids[index]);
            m.selected = Some(key.clone());
            m.picture = None;
        }
        if let Some(key) = &m.selected {
            if let Some(session) = s.selected.take() {
                s.node_attrs
                    .push((session, "aria-current".into(), "true".into()));
            }
            s.selected = Some(key.clone());
        }
        let inset = s.node_radius + s.edge_width;
        for (node, id) in s.graph.nodes.iter_mut().zip(&m.ids) {
            if let Some((x, y)) = m
                .canvas
                .graph()
                .get_node_key_by_id(*id)
                .and_then(|k| m.canvas.screen_position_of(k))
            {
                node.position = (
                    (x - inset) / (s.width as f32 - 2. * inset).max(1.),
                    (y - inset) / (s.height as f32 - 2. * inset).max(1.),
                );
            }
        }
    }

    pub(super) fn inspect(&self, key: String, reveal: bool) {
        let mut slot = self.mounted.borrow_mut();
        let Some(m) = slot.as_mut() else { return };
        let Some(index) = m.nodes.iter().position(|n| n.id == key) else {
            return;
        };
        let id = m.ids[index];
        m.canvas.select_member(id);
        if reveal
            && let Some(at) = m
                .canvas
                .graph()
                .get_node_key_by_id(id)
                .and_then(|k| m.canvas.screen_position_of(k))
        {
            let mut view = m.canvas.camera();
            view.offset.0 += m.size.0 as f32 / 2. - at.0;
            view.offset.1 += (m.size.1 + m.tier) as f32 / 2. - at.1;
            m.canvas.set_camera(view);
        }
        m.selected = Some(key);
        m.picture = None;
    }
    pub(super) fn pointer(&self, phase: cambium::PointerPhase, at: (f32, f32)) {
        use cambium::PointerPhase::*;
        if let Some(m) = self.mounted.borrow_mut().as_mut() {
            // Route only the front canvas's camera gesture; never the editing left drag.
            match phase {
                Down => m.canvas.pointer_down(PointerButton::Middle, at.0, at.1),
                Move => m.canvas.cursor_moved(at.0, at.1),
                Up => m.canvas.pointer_up(PointerButton::Middle, at.0, at.1),
                Cancel => m.canvas.pointer_cancel(),
            };
            m.picture = None;
        }
    }
    pub(super) fn zoom(&self, at: (f32, f32), dy: f32) {
        if let Some(m) = self.mounted.borrow_mut().as_mut() {
            gestures::wheel_zoom(&mut m.canvas, at, dy);
            m.picture = None;
        }
    }
    pub(super) fn fit(&self) {
        if let Some(m) = self.mounted.borrow_mut().as_mut() {
            m.fit();
        }
    }
    pub(super) fn leaf(&self, s: &Swatch, palette: impl Fn(&MereNodeKind) -> ColorF) -> FrontLeaf {
        let mut slot = self.mounted.borrow_mut();
        let mounted = slot
            .as_mut()
            .expect("swatch projects its front canvas before paint");
        let marks: Vec<_> = s
            .graph
            .nodes
            .iter()
            .zip(s.projected_positions())
            .filter(|(n, _)| matches!(n.kind, MereNodeKind::Graph(_)))
            .map(|(n, (_, at))| (at, palette(&n.kind)))
            .collect();
        let accent = marks
            .first()
            .map(|(_, c)| [c.r, c.g, c.b, c.a])
            .unwrap_or([0.4, 0.5, 0.55, 1.]);
        if mounted.accent != Some(accent) {
            mounted.canvas.set_palette([0., 0., 0., 0.], accent);
            mounted.accent = Some(accent);
            mounted.picture = None;
        }
        if !mounted.canvas.physics_paused() {
            mounted.picture = None;
        }
        let paint = mounted
            .picture
            .get_or_insert_with(|| {
                std::sync::Arc::new(mounted.canvas.embedded_graph_paint(s.width, s.height))
            })
            .clone();
        let tier = (mounted.tier > 0).then(|| {
            let mut hud = s.clone();
            hud.graph.nodes.drain(..mounted.nodes.len());
            hud.relations.drain(..mounted.edges.len());
            hud.paint_leaf(palette)
        });
        FrontLeaf {
            tier,
            top: mounted.tier as f32,
            paint,
            marks,
            size: sprigging::Size {
                width: s.width as f32,
                height: s.height as f32,
            },
            dirty: true,
        }
    }
}

pub struct FrontLeaf {
    tier: Option<cambium::GraphCanvas>,
    top: f32,
    paint: std::sync::Arc<Vec<sprigging::PaintCmd>>,
    marks: Vec<((f32, f32), ColorF)>,
    size: sprigging::Size,
    dirty: bool,
}
impl sprigging::Leaf for FrontLeaf {
    fn measure(&mut self, _: sprigging::SizeHint, _: sprigging::SizeHint) -> sprigging::Size {
        self.size
    }
    fn paint(&mut self, cx: &mut sprigging::PaintCx<'_>) {
        cx.push_clip_rect(0., self.top, self.size.width, self.size.height - self.top);
        for cmd in self.paint.iter() {
            cx.emit(cmd.clone());
        }
        for ((x, y), color) in &self.marks {
            cx.fill_rect(x - 2., y - 2., 4., 4., *color);
        }
        cx.pop_clip();
        if let Some(tier) = &mut self.tier {
            cx.push_clip_rect(0., 0., self.size.width, self.top);
            tier.paint(cx);
            cx.pop_clip();
        }
        self.dirty = false;
    }
    fn paint_dirty(&self) -> bool {
        self.dirty
    }
}

impl MereViewState {
    /// Pane-local bookmark, independent of the resident's saved graph.
    pub fn camera_bookmark(&self) -> Option<cambium::scope_navigation::ScopeCamera> {
        let camera = self.front.place()?.camera;
        Some(cambium::scope_navigation::ScopeCamera {
            x: camera.offset.0,
            y: camera.offset.1,
            zoom: camera.zoom,
        })
    }

    pub fn restore_camera(&self, bookmark: cambium::scope_navigation::ScopeCamera) {
        if bookmark.valid()
            && let Some(m) = self.front.mounted.borrow_mut().as_mut()
        {
            m.canvas.set_camera(cartography::canvas::CameraView {
                offset: (bookmark.x, bookmark.y),
                zoom: bookmark.zoom,
            });
            m.picture = None;
        }
    }
}
