use super::*;

impl Canvas {
    pub fn node_color(&self, key: NodeKey) -> &'static str {
        palette::bg_hex(
            self.selected.contains(&key),
            self.node_states
                .get(&key)
                .copied()
                .unwrap_or(NodeState::Idle),
        )
    }

    pub fn node_state_color(&self, key: NodeKey) -> &'static str {
        palette::bg_hex(
            false,
            self.node_states
                .get(&key)
                .copied()
                .unwrap_or(NodeState::Idle),
        )
    }

    pub fn set_palette(&mut self, backdrop: [f32; 4], edge: [f32; 4]) {
        self.backdrop = ColorF::new(backdrop[0], backdrop[1], backdrop[2], backdrop[3]);
        self.style.edge_color = ColorF::new(edge[0], edge[1], edge[2], edge[3]);
    }

    pub fn set_derived_face_palette(&mut self, palette: DerivedFacePalette) {
        self.derived_face_palette = palette;
    }

    pub fn derived_face_palette(&self) -> DerivedFacePalette {
        self.derived_face_palette
    }

    pub fn node_material(&self, key: NodeKey) -> seiche::NodeMaterial {
        self.member_of(key)
            .and_then(|id| self.node_materials.get(&id).copied())
            .or_else(|| {
                self.requested_node_mark(key)?
                    .material
                    .map(|material| seiche::NodeMaterial {
                        restitution: material.restitution,
                        friction: material.friction,
                        density: material.density,
                        ..Default::default()
                    })
            })
            .unwrap_or_default()
    }

    pub fn set_node_mark_material(
        &mut self,
        id: uuid::Uuid,
        material: scenograph::presentation::Material,
    ) {
        self.set_node_material(
            id,
            seiche::NodeMaterial {
                restitution: material.restitution,
                friction: material.friction,
                density: material.density,
                ..Default::default()
            },
        );
    }

    pub fn set_node_material(&mut self, id: uuid::Uuid, material: seiche::NodeMaterial) {
        if let Some(key) = self.graph.get_node_key_by_id(id) {
            self.node_materials.insert(id, material);
            self.physics.set_node_materials(vec![(key, material)]);
        }
    }

    pub fn clear_node_material(&mut self, id: uuid::Uuid) {
        if self.node_materials.remove(&id).is_some()
            && let Some(key) = self.graph.get_node_key_by_id(id)
        {
            let material = self.node_material(key);
            self.physics.set_node_materials(vec![(key, material)]);
        }
    }

    pub fn node_size(&self, key: NodeKey) -> f32 {
        const DEFAULT: f32 = 36.0;
        const MAX: f32 = 88.0;
        if let Some(&s) = self.member_of(key).and_then(|id| self.node_sizes.get(&id)) {
            return s;
        }
        if self.size_by_importance {
            let importance = self
                .channels
                .importance_held(self.importance_metric)
                .and_then(|weights| weights.get(&key).copied())
                .unwrap_or(0.0);
            return DEFAULT + importance * (MAX - DEFAULT);
        }
        if self.size_by_recency {
            let recency = self
                .channels
                .recency_held()
                .and_then(|recency| recency.values.get(&key).copied())
                .unwrap_or(0.0);
            return DEFAULT + recency * (MAX - DEFAULT);
        }
        if self.size_by_degree {
            let degree = self.graph.projected_neighbors(key).count();
            return (DEFAULT + 8.0 * degree as f32).min(MAX);
        }
        DEFAULT
    }

    pub fn set_node_size(&mut self, id: uuid::Uuid, size: f32) {
        if self.graph.get_node_key_by_id(id).is_some() {
            self.node_sizes.insert(id, size.clamp(16.0, 160.0));
            self.resettle_page(id);
        }
    }

    pub fn clear_node_size(&mut self, id: uuid::Uuid) {
        if self.graph.get_node_key_by_id(id).is_some() {
            self.node_sizes.remove(&id);
            self.resettle_page(id);
        }
    }
}
