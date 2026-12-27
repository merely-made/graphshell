use kernel::geometry::PortablePoint;
use kernel::graph::NodeKey;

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
    pub(super) node: NodeKey,
    origin: PortablePoint,
}

impl Canvas {
    pub fn describe_items(&self, cap: usize) -> CanvasDescription {
        let focused = self.focused_key().and_then(|key| self.map_scene.focused(key));
        let (width, height) = (self.view_w as f32, self.view_h as f32);
        let mut total = 0;
        let mut items = Vec::new();
        let displayed = self.map_frame().is_some();
        for (instance, page, action) in self.map_scene.described_items() {
            if !self.node_visible_in_canvas(page) {
                continue;
            }
            let rect = if displayed {
                let Some(item) = self.map_scene.view().item(instance) else { continue };
                let bounds = item.bounds;
                [bounds.origin.x, bounds.origin.y, bounds.size.w, bounds.size.h]
            } else {
                let Some(body) = self.node_billboard(page) else { continue };
                let r = body.screen_rect();
                [r.min.x, r.min.y, r.width(), r.height()]
            };
            total += 1;
            let [x, y, w, h] = rect;
            let on_screen = x + w > 0.0 && y + h > 0.0 && x < width && y < height;
            let is_focused = focused == Some(instance);
            if is_focused || (on_screen && items.len() < cap) {
                let Some(member) = self.member_of_described(action) else { continue };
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
        if self.roles.key_move.is_some()
            || self.drag.is_some_and(|drag| drag.moved)
            || !self.permits(node, ArrangementAction::Drag)
        {
            return false;
        }
        let Some(origin) = self.view.position_of(node) else {
            return false;
        };
        self.unpark();
        self.physics.set_dragging(true);
        self.place_pinned_node(node, origin);
        self.roles.key_move = Some(KeyMove { node, origin });
        self.roles.last_key_move = self.roles.key_move;
        true
    }

    pub fn key_move_offset(&self) -> Option<(f32, f32)> {
        let KeyMove { node, origin } = self.roles.last_key_move?;
        let at = self.view.position_of(node)?;
        let zoom = self.camera.zoom;
        Some(((at.x - origin.x) * zoom, (at.y - origin.y) * zoom))
    }

    pub fn key_moving(&self) -> Option<uuid::Uuid> {
        let node = self.roles.key_move?.node;
        self.graph.get_node(node).map(|node| node.id)
    }

    pub fn key_move_by(&mut self, dx: f32, dy: f32) -> bool {
        let Some(KeyMove { node, .. }) = self.roles.key_move else {
            return false;
        };
        let Some(at) = self.view.position_of(node) else {
            return false;
        };
        let zoom = self.camera.zoom.max(f32::EPSILON);
        self.place_pinned_node(node, PortablePoint::new(at.x + dx / zoom, at.y + dy / zoom));
        true
    }

    pub fn end_key_move(&mut self, drop: bool) -> bool {
        let Some(KeyMove { node, origin }) = self.roles.key_move.take() else {
            return false;
        };
        if !drop {
            self.place_pinned_node(node, origin);
        }
        self.physics.set_dragging(false);
        self.release_dragged(node);
        true
    }

    pub(crate) fn end_withdrawn_key_move(&mut self) {
        if let Some(KeyMove { node, .. }) = self.roles.key_move
            && !self.permits(node, ArrangementAction::Drag)
        {
            self.end_key_move(true);
        }
    }
}
