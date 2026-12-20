use kernel::geometry::PortablePoint;
use kernel::graph::NodeKey;

use super::Canvas;
use super::actions::{AdvertisedAction, ArrangementAction};

pub const DESCRIBED_ITEMS: usize = 200;

#[derive(Default)]
pub(super) struct DescribedKeyRegistry {
    pub(super) by_member: std::collections::HashMap<uuid::Uuid, u64>,
    by_key: std::collections::HashMap<u64, (uuid::Uuid, kernel::graph::SurfaceNodeLifetime)>,
}

impl DescribedKeyRegistry {
    fn key_for(&mut self, member: uuid::Uuid, life: kernel::graph::SurfaceNodeLifetime) -> u64 {
        if let Some(key) = self.by_member.get(&member) {
            if self.by_key.get(key) == Some(&(member, life)) {
                return *key;
            }
            self.by_key.remove(key);
        }
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_KEY: AtomicU64 = AtomicU64::new(1);
        let key = NEXT_KEY
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |key| {
                key.checked_add(1)
            })
            .expect("described action key space exhausted");
        self.by_member.insert(member, key);
        self.by_key.insert(key, (member, life));
        key
    }

    fn retain_live(&mut self, live: &std::collections::HashSet<uuid::Uuid>) {
        self.by_member.retain(|member, _| live.contains(member));
        self.by_key.retain(|_, (member, _)| live.contains(member));
    }

    pub(super) fn reconcile(&mut self, graph: &kernel::graph::Graph) {
        let live = graph.nodes().map(|(_, node)| node.id).collect();
        self.retain_live(&live);
        for (_, node) in graph.nodes() {
            if let Some(life) = graph.surface_node_lifetime(node.id) {
                self.key_for(node.id, life);
            }
        }
    }
}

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
        let focused = self.focused_key();
        let (width, height) = (self.view_w as f32, self.view_h as f32);
        let mut total = 0;
        let mut shown = Vec::new();
        let mut focused_shown = false;
        for (key, _) in self.graph.nodes() {
            if !self.node_visible_in_canvas(key) {
                continue;
            }
            total += 1;
            let Some(rect) = self.item_rect(key) else {
                continue;
            };
            let [x, y, w, h] = rect;
            let on_screen = x + w > 0.0 && y + h > 0.0 && x < width && y < height;
            let is_focused = focused == Some(key);
            if (on_screen && shown.len() < cap) || is_focused {
                focused_shown |= is_focused;
                shown.push((key, rect));
            }
        }
        if shown.len() > cap && focused_shown {
            let last_other = shown.iter().rposition(|(key, _)| Some(*key) != focused);
            if let Some(index) = last_other {
                shown.remove(index);
            }
        }
        let items = shown
            .into_iter()
            .filter_map(|(key, rect)| {
                let node = self.graph.get_node(key)?;
                let action_key = *self.described_keys.by_member.get(&node.id)?;
                self.member_of_described(action_key)?;
                Some(DescribedItem {
                    key: action_key,
                    member: node.id,
                    name: self.graph.node_display_label(key),
                    rect,
                    actions: self.actions_of(key),
                    focused: focused == Some(key),
                })
            })
            .collect();
        CanvasDescription { items, total }
    }

    pub fn member_of_described(&self, key: u64) -> Option<uuid::Uuid> {
        let (member, life) = *self.described_keys.by_key.get(&key)?;
        (self.graph.surface_node_lifetime(member) == Some(life)).then_some(member)
    }

    fn item_rect(&self, key: NodeKey) -> Option<[f32; 4]> {
        let (x, y) = self.screen_position_of(key)?;
        let side = self.node_size(key) * self.camera.zoom;
        Some([x - side / 2.0, y - side / 2.0, side, side])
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
