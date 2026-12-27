use kernel::graph::apply::{self as graph_apply, GraphDelta, apply_graph_delta};

use super::*;

impl Canvas {
    pub fn add_scene_body(&mut self, position: (f32, f32), radius: f32, velocity: (f32, f32)) {
        self.physics.add_scene_body(
            seiche::NodeCollider::Ball { radius },
            Point2D::new(position.0, position.1),
            velocity,
        );
    }

    pub fn set_nodes_tangible(&mut self, tangible: bool) {
        self.physics.set_nodes_tangible(tangible);
    }

    pub fn register_resolved_image(
        &mut self,
        digest: [u8; 32],
        rgba: Vec<u8>,
        width: u32,
        height: u32,
    ) {
        let evicted = self.resolved_images.insert(digest, rgba, width, height);
        for digest in evicted {
            self.requested_images.remove(&digest);
        }
    }

    /// Only paint an image the host has already resolved. Map expansion
    /// cannot queue a fetch or a preview job.
    pub(crate) fn document_image(
        &self,
        member: uuid::Uuid,
        preview: bool,
    ) -> Option<(u64, netrender::ImageData)> {
        let (_, node) = self.graph.get_node_by_id(member)?;
        let image = if preview {
            node.preview()?
        } else {
            node.favicon()?
        };
        let (rgba, width, height) = self.resolved_images.peek(&image.digest)?;
        if width == 0 || height == 0 || width as u64 * height as u64 != (rgba.len() / 4) as u64 {
            return None;
        }
        Some((
            u64::from_le_bytes(image.digest[..8].try_into().ok()?),
            netrender::ImageData::from_bytes(width, height, rgba.as_ref().clone()),
        ))
    }

    pub fn has_resolved_image(&self, digest: &[u8; 32]) -> bool {
        self.resolved_images.contains(digest)
    }

    pub fn set_resolved_image_cache_limit_bytes(&mut self, limit_bytes: usize) {
        let evicted = self.resolved_images.set_limit(limit_bytes);
        for digest in evicted {
            self.requested_images.remove(&digest);
        }
    }

    pub fn resolved_image_cache_limit_bytes(&self) -> usize {
        self.resolved_images.limit_bytes()
    }

    pub fn resolved_image_cache_usage_bytes(&self) -> usize {
        self.resolved_images.used_bytes()
    }

    pub fn take_image_requests(&mut self) -> Vec<kernel::types::ImageRef> {
        std::mem::take(&mut self.pending_image_requests)
            .into_values()
            .collect()
    }

    pub(crate) fn request_image(&mut self, image: kernel::types::ImageRef) {
        if self.requested_images.insert(image.digest) {
            self.pending_image_requests.insert(image.digest, image);
        }
    }

    pub fn register_scene_sprite(
        &mut self,
        handle: impl Into<String>,
        rgba: Vec<u8>,
        width: u32,
        height: u32,
    ) {
        self.scene_sprite_textures
            .insert(handle.into(), (rgba.into(), width, height));
    }

    pub fn set_ambient(&mut self, sim: Box<dyn AmbientSim>) {
        self.ambient_tincture = sim.default_tincture();
        self.ambient = Some(sim);
    }

    pub fn clear_ambient(&mut self) {
        self.ambient = None;
    }

    pub fn set_ambient_tincture(&mut self, tincture: Tincture) {
        self.ambient_tincture = tincture;
    }

    pub fn load_scene(&mut self, spec: SceneSpec) {
        self.physics.load_scene(spec);
        self.settle_physics(SETTLE_TICKS);
    }

    pub fn clear_scene(&mut self) {
        self.physics.clear_scene();
    }

    pub fn clear_fluid(&mut self) {
        self.physics.clear_fluid();
    }

    pub fn node_size_tier(&self, key: NodeKey) -> usize {
        let size = self.node_size(key);
        SIZE_TIERS
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| (**a - size).abs().total_cmp(&(**b - size).abs()))
            .map(|(i, _)| i)
            .unwrap_or(1)
    }

    pub fn step_node_size_tier(&mut self, id: uuid::Uuid, delta: i32) -> usize {
        let Some((key, _)) = self.graph.get_node_by_id(id) else {
            return 1;
        };
        let current = self.node_size_tier(key) as i32;
        let next = (current + delta).clamp(0, SIZE_TIERS.len() as i32 - 1) as usize;
        self.set_node_size(id, SIZE_TIERS[next]);
        next
    }

    pub fn focused_url(&self) -> Option<&str> {
        if self.selected.len() != 1 {
            return None;
        }
        let key = *self.selected.iter().next()?;
        self.graph.get_node(key).map(|n| n.url())
    }

    pub fn focused_node_screen(&self) -> Option<(f32, f32)> {
        if self.selected.len() != 1 {
            return None;
        }
        let key = *self.selected.iter().next()?;
        let world = self.view.position_of(key)?;
        Some(
            self.camera
                .to_screen(kernel::geometry::PortablePoint::new(world.x, world.y)),
        )
    }

    pub fn focused_member(&self) -> Option<uuid::Uuid> {
        if self.selected.len() != 1 {
            return None;
        }
        let key = *self.selected.iter().next()?;
        self.graph.get_node(key).map(|n| n.id)
    }

    pub fn navigate_member(&mut self, member: uuid::Uuid, url: &str) -> bool {
        let Some((key, _)) = self.graph.get_node_by_id(member) else {
            return false;
        };
        let _ = apply_graph_delta(
            &mut self.graph,
            GraphDelta::NavigateNode {
                key,
                url: url.to_string(),
            },
        );
        true
    }

    pub fn member_history_back(&mut self, member: uuid::Uuid) -> Option<String> {
        let (key, _) = self.graph.get_node_by_id(member)?;
        graph_apply::node_history_back(&mut self.graph, key)
    }

    pub fn member_history_forward(&mut self, member: uuid::Uuid) -> Option<String> {
        let (key, _) = self.graph.get_node_by_id(member)?;
        graph_apply::node_history_forward(&mut self.graph, key)
    }

    pub fn member_can_back(&self, member: uuid::Uuid) -> bool {
        match self.graph.get_node_by_id(member) {
            Some((key, _)) => self.graph.node_can_back(key),
            None => false,
        }
    }

    pub fn member_visited(&self, member: uuid::Uuid) -> bool {
        match self.graph.get_node_by_id(member) {
            Some((key, _)) => !self.graph.node_history_projection(key).entries.is_empty(),
            None => false,
        }
    }

    pub fn member_can_forward(&self, member: uuid::Uuid) -> bool {
        match self.graph.get_node_by_id(member) {
            Some((key, _)) => self.graph.node_can_forward(key),
            None => false,
        }
    }

    /// The page selected first is in front.
    pub fn selected_members(&self) -> Vec<uuid::Uuid> {
        let first = self
            .first_selected
            .filter(|key| self.selected.contains(key));
        let rest = self
            .selected
            .iter()
            .copied()
            .filter(|key| first != Some(*key));
        first
            .into_iter()
            .chain(rest)
            .filter_map(|k| self.graph.get_node(k).map(|n| n.id))
            .collect()
    }

    pub fn set_selected_members(&mut self, members: &[uuid::Uuid]) {
        let keys = members
            .iter()
            .filter_map(|id| self.graph.get_node_by_id(*id).map(|(k, _)| k));
        self.first_selected = keys.clone().next();
        let new: HashSet<NodeKey> = keys.collect();
        if new == self.selected {
            return;
        }
        self.sync_attention();
        self.selected = new;
        self.reconcile_derived();
    }

    pub fn connected_members(&self, member: uuid::Uuid) -> Vec<uuid::Uuid> {
        self.graph.component_members(member, &[])
    }
}
