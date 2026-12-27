use super::*;

const MANY_PAGES: usize = 256;

impl Canvas {
    pub(crate) fn reconcile_derived(&mut self) -> Vec<NodeKey> {
        if self.channels.bind_graph(&self.graph) {
            self.forget_graph_models();
            self.graph_view_epoch = self
                .graph_view_epoch
                .checked_add(1)
                .expect("Canvas epoch exhausted");
        }
        let changes = self
            .reconciled
            .replace(self.graph.structural_input_key())
            .and_then(|held| self.graph.changes_since(held))
            .map(|changes| (changes.touched(), changes))
            .filter(|(pages, _)| pages.len() <= MANY_PAGES);
        let Some((pages, changes)) = changes else {
            return self.reconcile_everything();
        };
        let moves = self.reconcile_members(&pages);
        let (left, moved) = (!moves.retired.is_empty(), !moves.is_empty());
        let gone = pages.iter().any(|page| self.graph.get_node(*page).is_none());
        if moved {
            self.sync_physics_nodes(moves.retired);
            self.update_node_document();
        }
        if !changes.pairs.is_empty() {
            self.push_links();
        }
        self.rebuild_moved_forces();
        if gone {
            self.resync_view_to_graph();
        }
        for page in &moves.arrived {
            if self.view.position_of(*page).is_none() {
                self.view.set_position(*page, Point2D::zero());
            }
        }
        if left {
            self.sync_arrangement_roles();
            self.rebind_map_focus();
        }
        if self.size_by_importance || self.size_by_recency {
            self.push_node_geometry();
        } else {
            self.push_page_geometry(&pages);
        }
        moves.arrived
    }

    fn reconcile_everything(&mut self) -> Vec<NodeKey> {
        let mut pages: Vec<NodeKey> = self.graph.nodes().map(|(key, _)| key).collect();
        let gone = self
            .map_scene
            .members()
            .map(|(key, _)| key)
            .filter(|key| self.graph.get_node(*key).is_none());
        pages.extend(gone);
        let moves = self.reconcile_members(&pages);
        let left = !moves.retired.is_empty();
        self.sync_physics_nodes(moves.retired);
        self.push_links();
        let live = |id: &uuid::Uuid| self.graph.get_node_key_by_id(*id).is_some();
        self.node_faces.retain(|id, _| live(id));
        self.node_sizes.retain(|id, _| live(id));
        self.node_sprites.retain(|id, _| live(id));
        self.node_sprite_hulls.retain(|id, _| live(id));
        self.node_materials.retain(|id, _| live(id));
        for positions in [&mut self.strategy_positions, &mut self.paused_positions]
            .into_iter()
            .flatten()
        {
            positions.retain(|(key, _)| self.graph.get_node(*key).is_some());
        }
        self.rebuild_moved_forces();
        self.update_node_document();
        self.resync_view_to_graph();
        if left {
            self.sync_arrangement_roles();
            self.rebind_map_focus();
        }
        self.push_node_geometry();
        moves.arrived
    }

    pub(crate) fn push_links(&mut self) {
        let topology = self.controller_topology();
        self.physics.sync_edge_topology(topology);
    }

    fn sync_physics_nodes(&mut self, retired: Vec<NodeKey>) {
        let nodes = self
            .graph
            .nodes()
            .map(|(key, _)| (key, Point2D::zero()))
            .collect();
        self.physics.sync_nodes_retiring(nodes, retired);
        self.sync_fold_motion();
    }

    fn rebuild_moved_forces(&mut self) {
        self.rebuild_coupling_forces();
        if self.physics_forces_are_graph_bound() && !self.laws_are_current() {
            self.rebuild_law_forces();
        }
    }

    pub(crate) fn push_geometry_of(&mut self, member: uuid::Uuid) {
        match self.graph.get_node_key_by_id(member) {
            Some(page) if self.sizes_sent => self.push_page_geometry(&[page]),
            _ => self.push_node_geometry(),
        }
    }

    fn push_page_geometry(&mut self, pages: &[NodeKey]) {
        let mut resized = false;
        let mut colliders = Vec::new();
        for &page in pages {
            if self.graph.get_node(page).is_none() {
                resized |= self.strategy_footprints.remove(&page).is_some();
                continue;
            }
            let size = self.node_size(page);
            resized |= self.strategy_footprints.insert(page, size) != Some(size);
            colliders.push((page, self.node_collider(page)));
        }
        if resized {
            self.strategy_footprint_revision = self.strategy_footprint_revision.wrapping_add(1);
            let radii = self.strategy_footprints.iter();
            self.view.set_radii(radii.map(|(&page, size)| (page, size / 2.0)));
        }
        if !colliders.is_empty() {
            self.physics.set_node_colliders(colliders);
        }
    }

    pub(crate) fn push_node_geometry(&mut self) {
        if self.size_by_importance {
            self.recompute_importance();
        }
        if self.size_by_recency {
            self.recompute_recency();
        }
        let radii: Vec<(NodeKey, f32)> = self
            .graph
            .nodes()
            .map(|(key, _)| (key, self.node_size(key) / 2.0))
            .collect();
        let footprints: HashMap<NodeKey, f32> = radii
            .iter()
            .map(|&(key, radius)| (key, radius * 2.0))
            .collect();
        if footprints != self.strategy_footprints {
            self.strategy_footprints = footprints;
            self.strategy_footprint_revision = self.strategy_footprint_revision.wrapping_add(1);
        }
        self.view.set_radii(radii.iter().copied());
        let colliders: Vec<(NodeKey, seiche::NodeCollider)> = self
            .graph
            .nodes()
            .map(|(key, _)| (key, self.node_collider(key)))
            .collect();
        self.physics.set_node_colliders(colliders);
        self.sizes_sent = true;
    }

    pub(crate) fn node_collider(&self, key: NodeKey) -> seiche::NodeCollider {
        let size = self.node_size(key);
        let half = size / 2.0;
        if let Some(hull) = self.node_sprite_hull(key).filter(|h| h.len() >= 3) {
            let points = hull
                .iter()
                .map(|&(nx, ny)| (nx * size, ny * size))
                .collect();
            return seiche::NodeCollider::Hull {
                points,
                fallback: half,
            };
        }
        let shape = self.node_shape(key);
        if let Some(outline) = shape.outline() {
            return seiche::NodeCollider::Hull {
                points: outline.iter().map(|&(x, y)| (x * size, y * size)).collect(),
                fallback: half,
            };
        }
        match shape {
            NodeShape::Circle => seiche::NodeCollider::Ball { radius: half },
            NodeShape::Square => seiche::NodeCollider::Square { half },
            NodeShape::RoundedSquare => seiche::NodeCollider::RoundedSquare {
                half,
                border: half * 0.3,
            },
            NodeShape::Diamond | NodeShape::Hexagon => seiche::NodeCollider::Square { half },
        }
    }

    pub(crate) fn resettle_for_size(&mut self) {
        self.push_node_geometry();
        self.physics.settle(SIZE_RESETTLE_TICKS);
    }

    pub(crate) fn resettle_page(&mut self, member: uuid::Uuid) {
        self.push_geometry_of(member);
        self.physics.settle(SIZE_RESETTLE_TICKS);
    }

    pub(crate) fn resync_view_to_graph(&mut self) {
        let positions: Vec<(NodeKey, Point2D<f32>)> = self
            .graph
            .nodes()
            .map(|(key, _node)| {
                let pos = self.view.position_of(key).unwrap_or_else(Point2D::zero);
                (key, pos)
            })
            .collect();
        self.view.apply_snapshot(&LayoutSnapshot {
            positions,
            scene: Vec::new(),
            fluid: Vec::new(),
            fluid_radius: 0.0,
            energy: 0.0,
            speed: 0.0,
            generation: self.generation,
        });
    }
}
