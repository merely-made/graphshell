use super::*;
use crate::source::{GraphSource, SAVED_SCENE_LAYOUT};
use cartography::canvas::{CardMotion, saved_scene, scene_host};
use scenery::paint::{PaintStyle, StandardPainter, paint_view};
#[path = "front/faces.rs"]
mod faces;
use faces::{Faces, FrontPainter, Looks};
use scenery::{
    Button, Camera, FitSettings, Gestures, Input, NoSlots, PointerKind, SceneChanges, SceneView,
    ViewId, ViewInput, ViewRequest,
};
use sceno::{
    Footprint, InstanceId, ProjectedItem, Representation, RoutedRelation, Scene, Size2, SourceRef,
    Transform2, Vec2,
};
use scenotime::{Revision, SceneEpoch, SceneSnapshot};
use std::cell::RefCell;
use std::sync::Arc;
use uuid::Uuid;

type Swatch = GraphCanvasSwatch<String, MereNodeKind>;
type Scope = (Option<Uuid>, Option<SessionId>, String);
type Node = GraphCanvasNode<String, MereNodeKind>;

#[derive(Default)]
pub(super) struct Front {
    mounted: RefCell<Option<Box<Mounted>>>,
    resume: RefCell<Option<Place>>,
}

#[derive(Debug, Clone, PartialEq)]
struct Place {
    scope: Scope,
    camera: Camera,
    selected: Option<String>,
    size: (u32, u32),
    tier: u32,
    layout: String,
}

struct Mounted {
    view: SceneView,
    scene: SceneSnapshot,
    gestures: Gestures,
    motion: Option<CardMotion>,
    nodes: Vec<Node>,
    edges: Vec<GraphCanvasRelation<String>>,
    scope: Scope,
    layout: String,
    size: (u32, u32),
    tier: u32,
    source: Option<GraphSource>,
    physics: bool,
    picture: Option<Arc<Vec<sprigging::PaintCmd>>>,
    faces: Faces,
    colors: Vec<ColorF>,
    selected: Option<String>,
}

impl Front {
    fn place(&self) -> Option<Place> {
        self.mounted
            .borrow()
            .as_ref()
            .map(|m| m.place())
            .or_else(|| self.resume.borrow().clone())
    }
}

impl std::fmt::Debug for Front {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Front").field(&self.place()).finish()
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
    fn place(&self) -> Place {
        Place {
            scope: self.scope.clone(),
            camera: self.view.camera(),
            selected: self.selected.clone(),
            size: self.size,
            tier: self.tier,
            layout: self.layout.clone(),
        }
    }

    fn new(
        s: &Swatch,
        scope: Scope,
        layout: &str,
        tier: u32,
        catalog: (usize, usize),
        model: &MereViewModel,
    ) -> Self {
        let saved = model
            .source
            .as_ref()
            .filter(|_| layout == SAVED_SCENE_LAYOUT)
            .and_then(saved_for);
        let mut positions = HashMap::new();
        let mut sizes = HashMap::new();
        let mut members = Vec::new();
        if let Some(saved) = &saved {
            positions.extend(saved.cartography.iter());
            sizes.extend(saved.cartography.size_iter());
        }
        let nodes = s.graph.nodes[..catalog.0].to_vec();
        let edges = s.relations[..catalog.1].to_vec();
        let mut scene = Scene::new();
        let mut sources = sceno::SourceInterner::for_scene(&scene);
        let mut keys = HashMap::with_capacity(nodes.len());
        let mut selected = None;
        // The swatch already includes solved placements and folded summaries.
        // The session strip is chrome, never part of the arrangement or motion.
        for (node, (_, at)) in nodes.iter().zip(s.projected_positions()) {
            let uuid = Uuid::parse_str(&node.id).ok();
            members.push(uuid);
            let (x, y) = uuid
                .and_then(|id| positions.get(&id).copied())
                .unwrap_or(at);
            let diameter = uuid
                .and_then(|id| sizes.get(&id).copied())
                .unwrap_or(36.)
                .clamp(16., 160.);
            if let Some(saved) = &saved
                && uuid.is_some_and(|id| saved.selected.contains(&id))
                && selected.is_none()
            {
                selected = Some(node.id.clone());
            }
            let source = sources.intern(&mut scene, SourceRef::new("mere", node.id.clone()));
            keys.insert(&node.id, InstanceId(scene.items.len() as u32));
            scene.items.push(ProjectedItem {
                source,
                space: Scene::WORLD,
                transform: Transform2::translation(x, y),
                footprint: Footprint::Circle {
                    radius: diameter * 0.5,
                },
                representation: Representation::Glyph,
                layer: 0,
                visible: true,
                hit: None,
                channels: vec![],
            });
        }
        scene.relations = edges
            .iter()
            .filter(|e| e.visible)
            .filter_map(|e| {
                Some(RoutedRelation {
                    from: *keys.get(&e.from)?,
                    to: *keys.get(&e.to)?,
                    space: Scene::WORLD,
                    form: Default::default(),
                    points: vec![],
                    kind: None,
                    weight: None,
                    link_key: e.link_key.clone(),
                    marks: e.marks,
                    strength: Some(e.strength),
                })
            })
            .collect();
        let id = ViewId::mint();
        let scene = SceneSnapshot::from_dense(SceneEpoch(id.0), Revision(0), scene)
            .expect("resolved mere scene");
        let size = Size2::new(s.width.max(1) as f32, s.height.max(1) as f32);
        let mut view = SceneView::new(id, size, Default::default());
        let motion = (model.physics
            && cfg!(feature = "front-physics")
            && !saved.as_ref().is_some_and(|s| s.physics_paused))
        .then(|| {
            let mut motion = CardMotion::new();
            if let Some(saved) = &saved {
                let stage = saved_scene::scene_spec(saved).ok()?;
                motion.set_stage(&stage).ok()?;
            }
            motion.mount(scene.epoch, &scene.tables, true);
            Some(motion)
        })
        .flatten();
        let mut faces = Faces::default();
        if let (Some(source), Some(scene)) = (&model.source, &saved) {
            faces.members = members;
            faces.bind(source, scene);
        }
        let fit = if let Some(saved) = saved.filter(|_| tier == 0) {
            let (x, y) = saved.camera_offset;
            view.set_camera(Camera::flat(Vec2::new(x, y), saved.camera_zoom));
            false
        } else {
            true
        };
        let mut m = Self {
            view,
            scene,
            gestures: Gestures::new(Default::default()),
            motion,
            nodes,
            edges,
            scope,
            layout: layout.into(),
            size: (s.width, s.height),
            tier,
            source: model.source.clone(),
            physics: model.physics,
            picture: None,
            faces,
            colors: Vec::new(),
            selected,
        };
        m.present();
        if fit {
            m.fit();
        }
        m
    }

    fn present(&mut self) {
        let mut input = ViewInput::new(self.scene.epoch, self.scene.revision, &self.scene.tables);
        input.changes = SceneChanges::Nothing;
        if let Some(motion) = &self.motion {
            input.motion = Some(motion.shifter());
        }
        self.view.present(&input);
        self.picture = None;
    }

    fn camera(&mut self, camera: Camera) {
        if self.view.camera() != camera {
            self.view.set_camera(camera);
            self.present();
        }
    }

    fn fit(&mut self) {
        let full = self.view.size();
        self.view
            .resize(Size2::new(full.w, (full.h - self.tier as f32).max(1.)));
        let fitted = self.view.fitted(&FitSettings::map(), None);
        self.view.resize(full);
        if let Some(mut camera) = fitted {
            camera.offset.y += self.tier as f32;
            self.gestures.set_fitted_zoom(Some(camera.zoom));
            self.camera(camera);
        }
    }

    fn select(&mut self, key: &str, reveal: bool) {
        let Some(i) = self.nodes.iter().position(|n| n.id == key) else {
            return;
        };
        if reveal && let Some(item) = self.view.item(InstanceId(i as u32)) {
            let at = item.centre();
            let mut camera = self.view.camera();
            camera.offset.x += self.size.0 as f32 * 0.5 - at.x;
            camera.offset.y += (self.size.1 + self.tier) as f32 * 0.5 - at.y;
            self.camera(camera);
        }
        if self.selected.as_deref() != Some(key) {
            self.selected = Some(key.into());
            self.picture = None;
        }
    }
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
                && match (&m.source, &model.source) {
                    (Some(old), Some(new)) => old.same_scene(new),
                    (None, None) => true,
                    _ => false,
                }
                && m.physics == model.physics
        }) {
            let previous = slot
                .as_ref()
                .map(|m| m.place())
                .or_else(|| self.resume.borrow_mut().take());
            let mut m = Mounted::new(s, scope, layout, tier, catalog, model);
            if let Some(place) = previous
                && place.scope == m.scope
            {
                if place.size == m.size && place.tier == tier && place.layout == layout {
                    m.camera(place.camera);
                }
                if let Some(selected) = place.selected {
                    m.select(&selected, false);
                }
            }
            *slot = Some(Box::new(m));
        }
        let m = slot.as_mut().unwrap();
        // A provider swap changes paint only, including in the middle of a drag.
        if m.source != model.source {
            if let Some(source) = &model.source
                && !m.faces.members.is_empty()
                && let Some(scene) = saved_for(source)
            {
                m.faces.bind(source, &scene);
                m.picture = None;
            }
            m.source = model.source.clone();
        }
        if let Some(key) = &s.focus
            && m.selected.as_ref() != Some(key)
        {
            m.select(key, false);
        }
        if let Some(key) = &m.selected {
            if let Some(session) = s.selected.take() {
                s.node_attrs
                    .push((session, "aria-current".into(), "true".into()));
            }
            s.selected = Some(key.clone());
        }
        let inset = s.node_radius + s.edge_width;
        let size = sprigging::Size {
            width: s.width as f32,
            height: s.height as f32,
        };
        for item in m.view.items() {
            let node = &mut s.graph.nodes[item.instance.0 as usize];
            let centre = item.centre();
            node.position = s.viewport.unproject((centre.x, centre.y), size, inset);
            s.node_footprints.push(cambium::GraphCanvasNodeFootprint {
                id: node.id.clone(),
                width: item.bounds.size.w,
                height: item.bounds.size.h,
            });
        }
    }

    pub(super) fn inspect(&self, key: String, reveal: bool) {
        if let Some(m) = self.mounted.borrow_mut().as_mut() {
            m.select(&key, reveal);
        }
    }

    fn input(&self, event: Input) {
        let mut slot = self.mounted.borrow_mut();
        let Some(m) = slot.as_mut() else { return };
        if let Ok(handled) = m.gestures.handle(m.view.stamp(), &event, &m.view, &NoSlots) {
            for request in handled.requests {
                if let ViewRequest::Camera(camera) = request {
                    m.camera(camera);
                }
            }
        }
    }

    pub(super) fn pointer(&self, phase: cambium::PointerPhase, at: (f32, f32)) {
        use cambium::PointerPhase::*;
        let at = Vec2::new(at.0, at.1);
        let held = Default::default();
        self.input(match phase {
            Down => Input::Down {
                pointer: 0,
                kind: PointerKind::Mouse,
                button: Button::Middle,
                at,
                held,
                time: 0,
            },
            Move => Input::Move {
                pointer: 0,
                at,
                held,
            },
            Up => Input::Up {
                pointer: 0,
                at,
                held,
                time: 0,
            },
            Cancel => Input::Cancel { pointer: 0 },
        });
    }
    pub(super) fn zoom(&self, at: (f32, f32), dy: f32) {
        self.input(Input::Wheel {
            at: Vec2::new(at.0, at.1),
            delta: Vec2::new(0., dy),
            held: Default::default(),
        });
    }
    pub(super) fn fit(&self) {
        if let Some(m) = self.mounted.borrow_mut().as_mut() {
            m.fit();
        }
    }
    // Both the swatch and the leaf can be read more than once per frame, in
    // either order. Advance only on a host update, never as a side effect of paint.
    #[cfg(feature = "front-physics")]
    pub(super) fn advance(&self) {
        if let Some(m) = self.mounted.borrow_mut().as_mut()
            && let Some(motion) = &mut m.motion
            && motion.is_settling()
        {
            motion.tick();
            m.present();
        }
    }

    pub(super) fn leaf(&self, s: &Swatch, palette: impl Fn(&MereNodeKind) -> ColorF) -> FrontLeaf {
        let mut slot = self.mounted.borrow_mut();
        let m = slot.as_mut().expect("projected before paint");
        let mut changed = m.colors.len() != m.nodes.len();
        for (i, node) in m.nodes.iter().enumerate() {
            let color = palette(&node.kind);
            if let Some(old) = m.colors.get_mut(i) {
                if *old != color {
                    changed = true;
                    *old = color;
                }
            } else {
                m.colors.push(color);
            }
        }
        if changed {
            m.picture = None;
        }
        let paint = m
            .picture
            .get_or_insert_with(|| {
                let style = PaintStyle::default();
                let looks = Looks {
                    colors: &m.colors,
                    style: &style,
                    faces: &m.faces,
                    selected: m
                        .nodes
                        .iter()
                        .position(|n| Some(&n.id) == m.selected.as_ref()),
                };
                let mut painter = FrontPainter {
                    standard: StandardPainter::new(&m.view, &m.scene.tables, &style, &looks),
                    faces: &m.faces,
                    paths: Vec::new(),
                };
                Arc::new(paint_view(&m.view, None, &mut painter).commands)
            })
            .clone();
        let tier = (m.tier > 0).then(|| {
            let mut hud = s.clone();
            hud.graph.nodes.drain(..m.nodes.len());
            hud.relations.drain(..m.edges.len());
            hud.node_footprints
                .truncate(hud.node_footprints.len() - m.nodes.len());
            hud.paint_leaf(palette)
        });
        FrontLeaf {
            tier,
            top: m.tier as f32,
            paint,
            resources: m.faces.resources.clone(),
            size: sprigging::Size {
                width: s.width as f32,
                height: s.height as f32,
            },
            dirty: true,
        }
    }
}

fn saved_for(source: &GraphSource) -> Option<cartography::saved_scene::SavedSceneV3> {
    scene_host::find_scene(source.graph.facets(), &source.graph, source.container)?
        .ok()
        .filter(|scene| saved_scene::validate_scene(scene).is_ok())
}

pub struct FrontLeaf {
    tier: Option<cambium::GraphCanvas>,
    top: f32,
    paint: Arc<Vec<sprigging::PaintCmd>>,
    resources: Arc<scenery::paint::Resources>,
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
            if let sprigging::PaintCmd::DrawImage(item) = cmd {
                if let Some(pixels) = self.resources.images.get(item.image_key.1 as usize) {
                    cx.draw_image(item.clone(), pixels.clone());
                }
            } else {
                cx.emit(cmd.clone());
            }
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
    pub fn camera_bookmark(&self) -> Option<cambium::scope_navigation::ScopeCamera> {
        let camera = self.front.place()?.camera;
        Some(cambium::scope_navigation::ScopeCamera {
            x: camera.offset.x,
            y: camera.offset.y,
            zoom: camera.zoom,
        })
    }

    pub fn restore_camera(&self, bookmark: cambium::scope_navigation::ScopeCamera) {
        if bookmark.valid()
            && let Some(m) = self.front.mounted.borrow_mut().as_mut()
        {
            m.camera(Camera::flat(
                Vec2::new(bookmark.x, bookmark.y),
                bookmark.zoom,
            ));
        }
    }
}
