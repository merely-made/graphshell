//! The graph edge of the mounted scene. Petgraph can hand a page's row to
//! the next arrival. Neither the instance slot nor a described action can
//! follow that row into its next lifetime.
use super::Canvas;
use kernel::graph::{NodeKey, SurfaceNodeLifetime};
use scenery::{FrameStamp, ItemRef, SceneView, StackRule, ViewId, ViewSettings};
use sceno::{
    Footprint, InstanceId, ProjectedItem, Representation, Scene, Size2, SourceIx, SourceRef,
    Transform2,
};
use scenotime::{Revision, SceneEpoch, SceneSnapshot};
use std::collections::HashMap;
use uuid::Uuid;

mod endpoints;
mod upload;
pub(super) use endpoints::RouteEndpoint;
mod focus;
mod fold_motion;
mod preview;
mod projection;
mod stability;
#[cfg(test)]
mod tests;
use projection::Occurrence;

type Membership = (Uuid, SurfaceNodeLifetime);

struct Page {
    member: Membership,
    instances: Vec<InstanceId>,
}

#[derive(Clone)]
struct Binding {
    page: NodeKey,
    action: u64,
    occurrence: Option<Box<Occurrence>>,
    solid: Option<super::node_billboard::Solid>,
}

pub(super) struct MapScene {
    snapshot: SceneSnapshot,
    settings: stability::Settings,
    spatial: focus::Focus,
    fold_motion: fold_motion::FoldMotion,
    view: SceneView,
    focus: Option<InstanceId>,
    projected_pages: std::collections::HashSet<NodeKey>,
    pages: HashMap<NodeKey, Page>,
    slots: Vec<Option<Binding>>,
    changes: scenery::ChangeSet,
    by_action: HashMap<u64, InstanceId>,
}

impl Default for MapScene {
    fn default() -> Self {
        let id = ViewId::mint();
        let settings = ViewSettings {
            stack: StackRule::Depth,
            pose: scenery::Pose {
                stance: scenery::Stance::Upright,
                ..Default::default()
            },
            ..Default::default()
        };
        Self {
            settings: Default::default(),
            spatial: Default::default(),
            fold_motion: Default::default(),
            snapshot: SceneSnapshot::from_dense(SceneEpoch(id.0), Revision(0), Scene::new())
                .expect("empty map"),
            view: SceneView::new(id, Size2::default(), settings),
            focus: None,
            projected_pages: Default::default(),
            pages: HashMap::new(),
            slots: Vec::new(),
            changes: Default::default(),
            by_action: HashMap::new(),
        }
    }
}

impl MapScene {
    pub(super) fn membership(&self, page: NodeKey) -> Option<Membership> {
        Some(self.pages.get(&page)?.member)
    }

    pub(super) fn members(&self) -> impl Iterator<Item = (NodeKey, Membership)> + '_ {
        self.pages.iter().map(|(&key, page)| (key, page.member))
    }

    fn bump(&mut self) {
        self.snapshot.revision.0 = self
            .snapshot
            .revision
            .0
            .checked_add(1)
            .expect("Map revision exhausted");
    }

    pub(super) fn admit(&mut self, page: NodeKey, member: Membership) {
        let tables = &mut self.snapshot.tables;
        let source = SourceIx(tables.sources.len().try_into().expect("Map source limit"));
        tables.sources.push(Some(SourceRef::new(
            crate::MERE_GRAPH_ADAPTER,
            member.0.to_string(),
        )));
        self.pages.insert(
            page,
            Page {
                member,
                instances: Vec::new(),
            },
        );
        self.append(page, Self::plain_item(source), page.index() as i32);
    }

    fn plain_item(source: SourceIx) -> ProjectedItem {
        ProjectedItem {
            source,
            space: Scene::WORLD,
            transform: Transform2::default(),
            footprint: Footprint::Point,
            representation: Representation::Card,
            layer: 0,
            visible: true,
            hit: None,
            channels: vec![],
        }
    }

    fn append(&mut self, page: NodeKey, item: ProjectedItem, order: i32) -> InstanceId {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_KEY: AtomicU64 = AtomicU64::new(1);
        let action = NEXT_KEY
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |key| {
                key.checked_add(1)
            })
            .expect("described action key space exhausted");
        let tables = &mut self.snapshot.tables;
        let id = InstanceId(tables.items.len().try_into().expect("Map instance limit"));
        tables.items.push(Some(item));
        tables.item_order.push(Some(order));
        self.slots.push(Some(Binding {
            page,
            action,
            occurrence: None,
            solid: None,
        }));
        self.pages.get_mut(&page).unwrap().instances.push(id);
        self.by_action.insert(action, id);
        self.changes.items.push(id);
        self.bump();
        id
    }

    pub(super) fn retire(&mut self, key: NodeKey) {
        let Some(page) = self.pages.remove(&key) else {
            return;
        };
        self.projected_pages.remove(&key);
        let source = self.snapshot.tables.items[page.instances[0].0 as usize]
            .as_ref()
            .unwrap()
            .source;
        self.snapshot.tables.sources[source.0 as usize] = None;
        for id in page.instances {
            self.withdraw(id);
        }
    }

    pub(super) fn item_count(&self) -> usize {
        self.by_action.len()
    }

    pub(super) fn reference(&self, id: InstanceId) -> ItemRef {
        ItemRef {
            view: self.view.id(),
            epoch: self.snapshot.epoch,
            id,
        }
    }

    pub(super) fn described_ref(&self, action: u64) -> Option<ItemRef> {
        Some(self.reference(*self.by_action.get(&action)?))
    }

    pub(super) fn described_items(&self) -> impl Iterator<Item = (InstanceId, NodeKey, u64)> + '_ {
        self.slots.iter().enumerate().filter_map(|(i, binding)| {
            let binding = binding.as_ref()?;
            Some((InstanceId(i as u32), binding.page, binding.action))
        })
    }

    pub(super) fn appearance(
        &self,
        id: InstanceId,
        looks: &super::node_looks::LookTable,
    ) -> (super::node_looks::NodeLook, u16) {
        let page = self.page(id).expect("mounted page");
        let look = *looks.look(page).expect("presented look");
        let look = self.occurrence(id).map_or(look, |o| {
            o.look(
                self.snapshot.tables.items[id.0 as usize].as_ref().unwrap(),
                look,
            )
        });
        (look, self.item_marks(id, looks.marks(page)))
    }

    pub(super) fn mark_hovered(
        &self,
        hovered: Option<InstanceId>,
        looks: &mut super::node_looks::LookTable,
    ) {
        if let Some(key) = hovered.and_then(|id| self.page(id)) {
            looks.mark(key, super::node_looks::marks::HOVERED);
        }
    }

    pub(super) fn solid(&self, id: InstanceId) -> Option<super::node_billboard::Solid> {
        Marks(&self.slots).solid(id)
    }

    pub(super) fn described(&self, action: u64) -> Option<Membership> {
        self.membership(self.page(*self.by_action.get(&action)?)?)
    }

    pub(super) fn page(&self, id: InstanceId) -> Option<NodeKey> {
        Some(self.slots.get(id.0 as usize)?.as_ref()?.page)
    }
}

impl Canvas {
    /// The instances of a current graph member on this mount.
    pub fn map_items(&self, member: Uuid) -> impl Iterator<Item = ItemRef> + '_ {
        self.graph
            .get_node_key_by_id(member)
            .and_then(|key| self.map_scene.pages.get(&key))
            .filter(move |page| {
                page.member.0 == member
                    && self.graph.surface_node_lifetime(member) == Some(page.member.1)
            })
            .into_iter()
            .flat_map(|page| page.instances.iter())
            .map(|&instance| self.map_scene.reference(instance))
    }

    pub(super) fn current_page(&self, item: ItemRef) -> Option<NodeKey> {
        self.member_of_map_item(item)?;
        self.map_scene
            .page(item.id)
            .filter(|&page| self.node_visible_in_canvas(page))
    }

    pub fn member_of_map_item(&self, item: ItemRef) -> Option<Uuid> {
        let map = &self.map_scene;
        if item.view != map.view.id() || item.epoch != map.snapshot.epoch {
            return None;
        }
        let page = map.page(item.id)?;
        let (member, life) = map.membership(page)?;
        (self.graph.surface_node_lifetime(member) == Some(life)).then_some(member)
    }
}

struct Marks<'a>(&'a [Option<Binding>]);

impl Marks<'_> {
    fn solid(&self, id: InstanceId) -> Option<super::node_billboard::Solid> {
        self.0[id.0 as usize].as_ref()?.solid
    }
}

impl scenery::MarkSource for Marks<'_> {
    fn body(&self, id: InstanceId, _: &ProjectedItem) -> scenograph::presentation::Body {
        use scenograph::presentation::{Body, Silhouette};
        self.solid(id).map_or(Default::default(), |s| {
            let shape = match s.shape {
                Silhouette::Square if s.corner_radius > 0. => Silhouette::RoundedSquare,
                shape => shape,
            };
            Body::Silhouette(shape)
        })
    }
    fn pose(&self, id: InstanceId, _: &ProjectedItem) -> Option<scenery::Pose> {
        Some(scenery::Pose {
            stance: scenery::Stance::Upright,
            corner: self.solid(id)?.corner_radius,
            ..Default::default()
        })
    }
}
impl scenery::LiftSource for Marks<'_> {
    fn lift(&self, id: InstanceId) -> f32 {
        self.solid(id).map_or(0., |s| s.height)
    }
}

struct Positions<'a> {
    focus: &'a focus::Focus,
    slots: &'a [Option<Binding>],
    places: &'a super::node_places::Places,
}
impl scenery::PositionSource for Positions<'_> {
    fn position(&self, id: InstanceId) -> Option<sceno::Vec2> {
        if let Some(at) = self.focus.positions.get(&id) {
            return Some(*at);
        }
        let slot = self.slots[id.0 as usize].as_ref()?;
        if let Some(o) = slot.occurrence.as_deref() {
            return o.position();
        }
        let at = self.places.get(slot.page)?;
        Some(sceno::Vec2::new(at.x, at.y))
    }
}

impl MapScene {
    pub(super) fn present(
        &mut self,
        size: Size2,
        camera: scenery::Camera,
        looks: &super::node_looks::LookTable,
        places: &super::node_places::Places,
        grammar: bool,
        visible: impl Fn(NodeKey) -> bool,
    ) {
        use super::node_looks::marks;
        let tables = &mut self.snapshot.tables;
        for (index, binding) in self.slots.iter_mut().enumerate() {
            let Some(binding) = binding else { continue };
            let item = tables.items[index].as_mut().unwrap();
            let key = binding.page;
            let look = looks
                .look(key)
                .map(|&look| (look, marks::attention(looks.marks(key))));
            if binding.prepare(item, grammar, visible(key), places.get(key), look) {
                self.changes.items.push(InstanceId(index as u32));
            }
        }
        let positions = Positions {
            focus: &self.spatial,
            slots: &self.slots,
            places,
        };
        let marks = Marks(&self.slots);
        self.view.resize(size);
        self.view.set_camera(camera);
        let mut input =
            scenery::ViewInput::new(self.snapshot.epoch, self.snapshot.revision, tables);
        input.changes = if self.changes.items.is_empty() {
            scenery::SceneChanges::Nothing
        } else {
            scenery::SceneChanges::Some(&self.changes)
        };
        input.motion = Some(&positions);
        input.lift = Some(&marks);
        input.marks = &marks;
        self.view.present(&input);
        self.changes.items.clear();
    }

    pub(super) fn input_view(&mut self, camera: scenery::Camera) -> &SceneView {
        // The camera can have moved between events. Picks still use presented geometry.
        self.view.set_camera(camera);
        &self.view
    }

    pub(super) fn view(&self) -> &SceneView {
        &self.view
    }

    pub(super) fn primary(&self, page: NodeKey) -> Option<InstanceId> {
        self.pages.get(&page)?.instances.first().copied()
    }
}

impl Canvas {
    pub(super) fn action_of_member(&self, member: Uuid) -> Option<u64> {
        let first = self.map_items(member).next()?;
        Some(self.map_scene.slots[first.id.0 as usize].as_ref()?.action)
    }

    #[cfg(test)]
    pub(super) fn member_actions(&self) -> HashMap<Uuid, u64> {
        self.map_scene
            .members()
            .map(|(page, (member, _))| {
                let id = self.map_scene.primary(page).unwrap();
                (
                    member,
                    self.map_scene.slots[id.0 as usize].as_ref().unwrap().action,
                )
            })
            .collect()
    }

    pub(crate) fn pick_at(&self, point: (f32, f32)) -> Option<NodeKey> {
        self.pick_page(point).map(|(page, _)| page)
    }

    pub(super) fn pick_page(&self, point: (f32, f32)) -> Option<(NodeKey, InstanceId)> {
        let preview = self.map_preview();
        let view = preview.as_ref().unwrap_or(&self.map_scene.view);
        let id = view.item_at(sceno::Vec2::new(point.0, point.1))?;
        self.member_of_map_item(view.item_ref(id))?;
        let page = self.map_scene.page(id)?;
        self.node_visible_in_canvas(page).then_some((page, id))
    }

    pub(super) fn map_label(&self, instance: InstanceId) -> String {
        if let Some(name) = self
            .map_scene
            .occurrence(instance)
            .and_then(Occurrence::label)
        {
            return name.to_owned();
        }
        self.map_scene
            .page(instance)
            .map(|page| self.graph.node_display_label(page))
            .unwrap_or_default()
    }

    pub fn map_frame(&self) -> Option<FrameStamp> {
        let stamp = self.map_scene.view.stamp();
        (stamp.frame.0 != 0).then_some(stamp)
    }

    /// A late event must be checked against the frame it actually targeted.
    pub fn map_item_at(&self, stamp: FrameStamp, point: (f32, f32)) -> Option<ItemRef> {
        let view = &self.map_scene.view;
        if self.map_frame()? != stamp {
            return None;
        }
        let item = view.item_ref(view.item_at(sceno::Vec2::new(point.0, point.1))?);
        self.member_of_map_item(item)?;
        Some(item)
    }
}
