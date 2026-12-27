use super::*;
use crate::canvas::node_looks::NodeLook;
use kernel::geometry::PortablePoint;
use scenograph::attention::Attention;

impl Binding {
    pub(super) fn prepare(
        &mut self,
        item: &mut ProjectedItem,
        grammar: bool,
        visible: bool,
        at: Option<PortablePoint>,
        look: Option<(NodeLook, Attention)>,
    ) -> bool {
        let projection = self.occurrence.as_deref();
        let show = visible
            && look.is_some()
            && match projection {
                Some(o) => o.visible(),
                None => at.is_some_and(|p| p.x.is_finite() && p.y.is_finite()),
            };
        let solid = look.map(|(look, attention)| {
            projection
                .map_or(look, |o| o.look(item, look))
                .solid(grammar, attention)
        });
        if self.solid == solid && item.visible == show {
            return false;
        }
        item.visible = show;
        self.solid = solid;
        if let Some(solid) = solid
            && (projection.is_none() || matches!(item.footprint, Footprint::Point))
        {
            item.footprint = Footprint::Rect {
                size: Size2::new(solid.side, solid.side),
            };
        }
        true
    }
}

impl Canvas {
    pub(in crate::canvas) fn map_position(&self, id: InstanceId) -> Option<PortablePoint> {
        let map = &self.map_scene;
        let page = map.page(id)?;
        if let Some(at) = map.spatial.positions.get(&id) {
            return Some(PortablePoint::new(at.x, at.y));
        }
        if let Some(o) = map.occurrence(id) {
            let item = map.snapshot.tables.items[id.0 as usize].as_ref()?;
            let at = o.position().unwrap_or(item.transform.translate);
            return o.visible().then_some(PortablePoint::new(at.x, at.y));
        }
        self.view
            .position_of(page)
            .map(|p| PortablePoint::new(p.x, p.y))
    }

    pub(in crate::canvas) fn map_preview(&self) -> Option<SceneView> {
        if self.map_frame().is_some() {
            return None;
        }
        let map = &self.map_scene;
        let mut tables = map.snapshot.tables.clone();
        let mut slots = map.slots.clone();
        let mut positions = HashMap::new();
        for (id, key, _) in map.described_items() {
            let at = self.map_position(id);
            if let Some(p) = at {
                positions.insert(id, sceno::Vec2::new(p.x, p.y));
            }
            let index = id.0 as usize;
            slots[index].as_mut()?.prepare(
                tables.items[index].as_mut()?,
                self.graph_grammar,
                self.node_visible_in_canvas(key),
                at,
                Some((self.node_look(key), self.attention_of_key(key))),
            );
        }
        let size = Size2::new(self.view_w.max(1) as f32, self.view_h.max(1) as f32);
        let mut view = SceneView::new(map.view.id(), size, map.view.settings().clone());
        view.set_camera(self.camera.shared());
        let marks = Marks(&slots);
        let mut input = scenery::ViewInput::new(map.snapshot.epoch, map.snapshot.revision, &tables);
        input.motion = Some(&positions);
        input.lift = Some(&marks);
        input.marks = &marks;
        view.present(&input);
        Some(view)
    }
}
