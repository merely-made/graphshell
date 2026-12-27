use super::*;

impl Canvas {
    pub fn cartography_geometry(&self) -> pandect::CartographyGeometry {
        pandect::CartographyGeometry::from_positions(
            self.view
                .positions()
                .filter_map(|(key, p)| self.graph.get_node(key).map(|node| (node.id, (p.x, p.y)))),
        )
        .with_sizes(self.node_sizes.iter().map(|(&id, &size)| (id, size)))
        .with_size_by_degree(self.size_by_degree)
        .with_size_by_importance(self.size_by_importance)
        .with_importance_metric(self.importance_metric.as_code())
        .with_sprites(self.node_sprites.iter().map(|(&id, uri)| (id, uri.clone())))
        .with_sprite_hulls(
            self.node_sprite_hulls
                .iter()
                .map(|(&id, hull)| (id, hull.clone())),
        )
        .with_materials(
            self.node_materials
                .iter()
                .map(|(&id, mat)| (id, (mat.restitution, mat.friction, mat.density))),
        )
        .with_faces(
            self.node_faces
                .iter()
                .map(|(&id, face)| (id, face.as_code().to_string())),
        )
        .with_seed(self.saved_seed())
        .with_regions(self.saved_regions())
        .with_mosaic(self.saved_mosaic())
        .retaining_members(|member| !self.is_derived_member(*member))
    }

    pub fn node_position(&self, key: NodeKey) -> Option<PortablePoint> {
        self.view
            .position_of(key)
            .map(|p| PortablePoint::new(p.x, p.y))
    }

    pub fn node_selected(&self, key: NodeKey) -> bool {
        self.selected.contains(&key)
    }

    pub fn node_shape(&self, key: NodeKey) -> NodeShape {
        self.node_shapes
            .get(&key)
            .copied()
            .or_else(|| match self.requested_node_mark(key)?.body {
                scenograph::presentation::Body::Silhouette(shape) => Some(shape),
                _ => None,
            })
            .unwrap_or_default()
    }

    pub fn node_face(&self, key: NodeKey) -> Face {
        let explicit = self.member_of(key).and_then(|id| self.node_faces.get(&id));
        explicit
            .or_else(|| self.requested_node_mark(key).map(|mark| &mark.paint))
            .cloned()
            .unwrap_or_else(|| {
                self.graph.get_node(key).map_or(Face::default(), |node| {
                    if node.favicon().is_some() {
                        Face::Favicon
                    } else {
                        Face::Derived
                    }
                })
            })
    }

    pub(crate) fn member_of(&self, key: NodeKey) -> Option<uuid::Uuid> {
        self.graph.get_node(key).map(|node| node.id)
    }

    pub fn set_render_gnodes_as_dom(&mut self, on: bool) {
        self.render_gnodes_as_dom = on;
    }

    pub fn seed_cartography(
        &mut self,
        positions: impl IntoIterator<Item = (uuid::Uuid, (f32, f32))>,
    ) {
        let resolved: Vec<(NodeKey, Point2D<f32>)> = positions
            .into_iter()
            .filter_map(|(id, (x, y))| {
                self.graph
                    .get_node_by_id(id)
                    .map(|(key, _)| (key, Point2D::new(x, y)))
            })
            .collect();
        if resolved.is_empty() {
            return;
        }
        for &(key, pos) in &resolved {
            self.view.set_position(key, pos);
        }
        if self.physics_paused {
            self.paused_positions = Some(self.view.positions().collect());
        }
        self.reset_frame_time();
        self.physics.seed(resolved);
        self.physics.halt();
    }

    pub fn apply_cartography_sizing(
        &mut self,
        sizes: impl IntoIterator<Item = (uuid::Uuid, f32)>,
        size_by_degree: bool,
        size_by_importance: bool,
    ) {
        self.size_by_degree = size_by_degree;
        self.size_by_importance = size_by_importance;
        for (id, size) in sizes {
            if self.graph.get_node_key_by_id(id).is_some() {
                self.node_sizes.insert(id, size.clamp(16.0, 160.0));
            }
        }
        self.push_node_geometry();
    }

    pub fn apply_cartography_sprites<'a>(
        &mut self,
        sprites: impl IntoIterator<Item = (uuid::Uuid, &'a str)>,
    ) {
        for (id, uri) in sprites {
            self.set_node_sprite(id, uri.to_string());
        }
    }

    pub fn apply_cartography_sprite_hulls(
        &mut self,
        hulls: impl IntoIterator<Item = (uuid::Uuid, Vec<(f32, f32)>)>,
    ) {
        for (id, hull) in hulls {
            self.set_node_sprite_hull(id, hull);
        }
    }

    pub fn apply_cartography_materials(
        &mut self,
        materials: impl IntoIterator<Item = (uuid::Uuid, (f32, f32, f32))>,
    ) {
        for (id, (restitution, friction, density)) in materials {
            self.set_node_material(
                id,
                seiche::NodeMaterial {
                    restitution,
                    friction,
                    density,
                    ..Default::default()
                },
            );
        }
    }

    pub fn apply_cartography_faces<'a>(
        &mut self,
        faces: impl IntoIterator<Item = (uuid::Uuid, &'a str)>,
    ) {
        for (id, code) in faces {
            self.set_node_face(id, Face::from_code(code));
        }
    }

    pub fn set_node_shapes(&mut self, shapes: HashMap<uuid::Uuid, NodeShape>) {
        let shapes = shapes
            .into_iter()
            .filter_map(|(id, shape)| self.graph.get_node_by_id(id).map(|(key, _)| (key, shape)))
            .collect();
        if self.node_shapes.set(shapes) {
            self.push_node_geometry();
        }
    }

    pub fn set_node_face(&mut self, id: uuid::Uuid, face: Face) {
        if self.graph.get_node_key_by_id(id).is_some() {
            self.node_faces.insert(id, face);
        }
    }

    pub fn clear_node_face(&mut self, id: uuid::Uuid) {
        self.node_faces.remove(&id);
    }

    pub fn clear_node_body(&mut self, id: uuid::Uuid) {
        if self.node_sprite_hulls.remove(&id).is_some() {
            self.push_geometry_of(id);
        }
    }

    pub fn set_node_sprite(&mut self, id: uuid::Uuid, data_uri: String) {
        if self.graph.get_node_key_by_id(id).is_some() {
            self.node_sprites.insert(id, data_uri);
            self.node_faces.insert(id, Face::Sprite);
        }
    }

    pub fn clear_node_sprite(&mut self, id: uuid::Uuid) {
        self.node_sprites.remove(&id);
        if self.node_faces.get(&id) == Some(&Face::Sprite) {
            self.node_faces.remove(&id);
        }
    }

    pub fn node_sprite(&self, key: NodeKey) -> Option<&str> {
        let id = self.member_of(key)?;
        self.node_sprites.get(&id).map(String::as_str)
    }

    pub fn set_node_sprite_hull(&mut self, id: uuid::Uuid, hull: Vec<(f32, f32)>) {
        if self.graph.get_node_key_by_id(id).is_some() {
            if hull.len() >= 3 {
                self.node_sprite_hulls.insert(id, hull);
            } else {
                self.node_sprite_hulls.remove(&id);
            }
            self.push_geometry_of(id);
        }
    }

    pub fn node_sprite_hull(&self, key: NodeKey) -> Option<&[(f32, f32)]> {
        let id = self.member_of(key)?;
        self.node_sprite_hulls.get(&id).map(Vec::as_slice)
    }

    pub fn seed_node_body(&mut self, id: uuid::Uuid) {
        if self.node_sprite_hulls.contains_key(&id) {
            return;
        }
        self.set_node_sprite_hull(
            id,
            vec![(-0.35, -0.35), (0.35, -0.35), (0.35, 0.35), (-0.35, 0.35)],
        );
    }

    pub fn set_size_by_degree(&mut self, on: bool) {
        self.size_by_degree = on;
        self.resettle_for_size();
    }

    pub fn size_by_degree(&self) -> bool {
        self.size_by_degree
    }

    pub fn set_size_by_importance(&mut self, on: bool) {
        self.size_by_importance = on;
        if on {
            self.recompute_importance();
        }
        self.resettle_for_size();
    }

    pub fn size_by_importance(&self) -> bool {
        self.size_by_importance
    }

    pub fn set_size_by_recency(&mut self, on: bool) {
        self.size_by_recency = on;
        if on {
            self.recompute_recency();
        }
        self.resettle_for_size();
    }

    pub fn size_by_recency(&self) -> bool {
        self.size_by_recency
    }

    pub fn set_importance_metric(&mut self, metric: ImportanceMetric) {
        self.importance_metric = metric;
        if self.size_by_importance {
            self.recompute_importance();
            self.resettle_for_size();
        }
    }

    pub fn importance_metric(&self) -> ImportanceMetric {
        self.importance_metric
    }

    pub fn apply_cartography_importance_metric(&mut self, code: &str) {
        self.importance_metric = ImportanceMetric::from_code(code);
    }

    pub(crate) fn recompute_importance(&mut self) {
        self.channels
            .importance(&self.graph, self.importance_metric);
    }

    pub(crate) fn recompute_recency(&mut self) {
        self.channels.recency(&self.graph);
    }

    pub fn node_height(&self, key: NodeKey) -> f32 {
        if !self.height_by_degree {
            return 0.0;
        }
        let degree = self.graph.projected_neighbors(key).count();
        (16.0 * degree as f32).min(80.0)
    }

    pub fn set_height_by_degree(&mut self, on: bool) {
        self.height_by_degree = on;
    }

    pub fn height_by_degree(&self) -> bool {
        self.height_by_degree
    }
}

#[cfg(test)]
#[path = "cartography/palette_tests.rs"]
mod palette_tests;

#[path = "cartography/appearance.rs"]
mod appearance;
