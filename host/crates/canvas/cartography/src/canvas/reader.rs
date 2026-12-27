use kernel::geometry::PortablePoint;
use scenery::ItemRef;

use super::Canvas;
use super::actions::{AdvertisedAction, ArrangementAction};

pub const DESCRIBED_ITEMS: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub struct DescribedItem {
    pub key: u64,
    pub member: uuid::Uuid,
    pub name: String,
    pub rect: [f32; 4],
    pub actions: Vec<AdvertisedAction>,
    pub focused: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CanvasDescription {
    pub items: Vec<DescribedItem>,
    pub total: usize,
}

impl CanvasDescription {
    pub fn name(&self) -> String {
        format!("{} of {} shown", self.items.len(), self.total)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct KeyMove {
    pub(super) item: ItemRef,
    origin: PortablePoint,
}

impl Canvas {
    pub fn describe_items(&self, cap: usize) -> CanvasDescription {
        let focused = self
            .focused_key()
            .and_then(|key| self.map_scene.focused(key));
        let (width, height) = (self.view_w as f32, self.view_h as f32);
        let mut total = 0;
        let mut items = Vec::new();
        let preview = self.map_preview();
        let view = preview.as_ref().unwrap_or(self.map_scene.view());
        for (instance, page, action) in self.map_scene.described_items() {
            if !self.node_visible_in_canvas(page) {
                continue;
            }
            let Some(item) = view.item(instance) else {
                continue;
            };
            let bounds = item.bounds;
            let rect = [
                bounds.origin.x,
                bounds.origin.y,
                bounds.size.w,
                bounds.size.h,
            ];
            total += 1;
            let [x, y, w, h] = rect;
            let on_screen = x + w > 0.0 && y + h > 0.0 && x < width && y < height;
            let is_focused = focused == Some(instance);
            if is_focused || (on_screen && items.len() < cap) {
                let Some(member) = self.member_of_described(action) else {
                    continue;
                };
                if items.len() == cap && is_focused {
                    items.pop();
                }
                items.push(DescribedItem {
                    key: action,
                    member,
                    name: self.map_label(instance),
                    rect,
                    actions: self.actions_of(page),
                    focused: is_focused,
                });
            }
        }
        CanvasDescription { items, total }
    }

    pub fn member_of_described(&self, key: u64) -> Option<uuid::Uuid> {
        let (member, life) = self.map_scene.described(key)?;
        (self.graph.surface_node_lifetime(member) == Some(life)).then_some(member)
    }

    pub fn pin_member(&mut self, member: uuid::Uuid) -> bool {
        let Some(key) = self.graph.get_node_key_by_id(member) else {
            return false;
        };
        self.pin_key(key)
    }

    pub fn begin_key_move(&mut self, member: uuid::Uuid) -> bool {
        let Some(node) = self.graph.get_node_key_by_id(member) else {
            return false;
        };
        let Some(id) = self.map_scene.focused(node) else {
            return false;
        };
        self.begin_item_move(self.map_scene.reference(id))
    }

    pub fn begin_described_move(&mut self, key: u64) -> bool {
        let Some(item) = self.map_scene.described_ref(key) else {
            return false;
        };
        self.begin_item_move(item)
    }

    fn begin_item_move(&mut self, item: ItemRef) -> bool {
        let Some(node) = self.map_scene.page(item.id) else {
            return false;
        };
        if self.roles.key_move.is_some()
            || self.drag.is_some()
            || self.member_of_map_item(item).is_none()
            || !self.node_visible_in_canvas(node)
            || !self.permits(node, ArrangementAction::Drag)
        {
            return false;
        }
        let Some(origin) = self.map_position(item.id) else {
            return false;
        };
        self.unpark();
        self.physics.set_dragging(true);
        self.map_scene.focus_item(item.id);
        if !self.map_focus_active() && !self.map_scene.projected(item.id) {
            self.place_pinned_node(node, origin);
        }
        self.roles.key_move = Some(KeyMove { item, origin });
        self.roles.last_key_move = self.roles.key_move;
        true
    }

    pub fn key_move_offset(&self) -> Option<(f32, f32)> {
        let KeyMove { item, origin } = self.roles.last_key_move?;
        let at = self.map_position(item.id)?;
        let zoom = self.camera.zoom;
        Some(((at.x - origin.x) * zoom, (at.y - origin.y) * zoom))
    }

    pub fn key_moving(&self) -> Option<uuid::Uuid> {
        self.member_of_map_item(self.roles.key_move?.item)
    }

    pub fn key_move_by(&mut self, dx: f32, dy: f32) -> bool {
        let Some(KeyMove { item, .. }) = self.roles.key_move else {
            return false;
        };
        let Some(at) = self.map_position(item.id) else {
            return false;
        };
        let zoom = self.camera.zoom.max(f32::EPSILON);
        let next = PortablePoint::new(at.x + dx / zoom, at.y + dy / zoom);
        if !self.move_presented_item(item.id, next) {
            let Some(node) = self.map_scene.page(item.id) else {
                return false;
            };
            self.place_pinned_node(node, next);
        }
        true
    }

    pub fn end_key_move(&mut self, drop: bool) -> bool {
        let Some(KeyMove { item, origin }) = self.roles.key_move.take() else {
            return false;
        };
        self.physics.set_dragging(false);
        let Some(node) = self.map_scene.page(item.id) else {
            return false;
        };
        if !drop && !self.move_presented_item(item.id, origin) {
            self.place_pinned_node(node, origin);
        }
        if !self.map_focus_active() && !self.map_scene.projected(item.id) {
            self.release_dragged(node);
        }
        true
    }

    pub(crate) fn end_withdrawn_key_move(&mut self) {
        if let Some(KeyMove { item, .. }) = self.roles.key_move
            && !self.map_scene.page(item.id).is_some_and(|node| {
                self.node_visible_in_canvas(node) && self.permits(node, ArrangementAction::Drag)
            })
        {
            self.end_key_move(true);
        }
    }
}
