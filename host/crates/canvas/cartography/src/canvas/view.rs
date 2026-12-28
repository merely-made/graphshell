use super::*;

pub(super) fn in_order(keys: impl IntoIterator<Item = NodeKey>) -> Vec<NodeKey> {
    let mut keys: Vec<NodeKey> = keys.into_iter().collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

impl Canvas {
    pub fn graph(&self) -> &Graph {
        &self.graph
    }

    pub fn facets(&self) -> &kernel::graph::NodeFacetStore {
        self.graph.facets()
    }

    pub fn overlay_facets(
        &mut self,
        facets: kernel::graph::NodeFacetStore,
    ) -> Result<(), kernel::graph::snapshot::ResourceSnapshotError> {
        self.graph.overlay_facets(facets)
    }

    pub fn camera(&self) -> CameraView {
        CameraView {
            offset: self.camera.offset,
            zoom: self.camera.zoom,
        }
    }

    pub fn set_camera(&mut self, view: CameraView) {
        self.follow = false;
        self.camera.zoom = if view.zoom.is_finite() && view.zoom > 0.0 {
            self.clamp_zoom(view.zoom)
        } else {
            1.0
        };
        self.camera.offset = view.offset;
    }

    pub fn viewport(&self) -> Viewport {
        Viewport {
            offset: self.camera.offset,
            zoom: self.camera.zoom,
            yaw: self.camera.yaw,
            tilt: self.camera.tilt,
            pan_velocity: {
                let v = self.map_gestures.glide_velocity();
                (v.x, v.y)
            },
            view: (self.view_w, self.view_h),
        }
    }

    pub fn set_viewport(&mut self, v: Viewport) {
        self.camera.offset = v.offset;
        self.camera.zoom = if v.zoom.is_finite() && v.zoom > 0.0 {
            self.clamp_zoom(v.zoom)
        } else {
            1.0
        };
        self.camera.yaw = v.yaw;
        self.camera.tilt = v.tilt.clamp(0.05, 1.0);
        self.map_gestures
            .restore_glide(sceno::Vec2::new(v.pan_velocity.0, v.pan_velocity.1));
        self.view_w = v.view.0.max(1);
        self.view_h = v.view.1.max(1);
    }

    pub fn set_isometric(&mut self, on: bool) {
        const ISO_TILT: f32 = 0.55;
        self.camera.tilt = if on { ISO_TILT } else { 1.0 };
    }

    pub fn is_isometric(&self) -> bool {
        self.camera.tilt < 1.0
    }

    pub fn orbit_by(&mut self, d_radians: f32) {
        self.camera.yaw += d_radians;
    }

    pub fn set_yaw(&mut self, yaw: f32) {
        self.camera.yaw = yaw;
    }

    pub fn set_tilt(&mut self, tilt: f32) {
        self.camera.tilt = tilt.clamp(0.05, 1.0);
    }

    pub fn yaw(&self) -> f32 {
        self.camera.yaw
    }

    pub fn tilt(&self) -> f32 {
        self.camera.tilt
    }

    pub fn is_scoped(&self) -> bool {
        self.scope.is_some()
    }

    pub fn isolate_selection(&mut self) {
        if self.selected.is_empty() {
            return;
        }
        let mut scope: HashSet<NodeKey> = self.selected.clone();
        for &key in &self.selected {
            scope.extend(self.graph.projected_neighbors(key));
        }
        self.exact_scope = None;
        self.scope = Some(in_order(scope));
    }

    pub fn scope_to_members(&mut self, members: impl IntoIterator<Item = uuid::Uuid>) {
        let keys: Vec<NodeKey> = members
            .into_iter()
            .filter_map(|id| self.graph.get_node_by_id(id).map(|(key, _)| key))
            .collect();
        self.exact_scope = None;
        self.scope = (!keys.is_empty()).then(|| in_order(keys));
    }

    pub fn scope_to_exact_members(&mut self, members: impl IntoIterator<Item = uuid::Uuid>) {
        let roster: std::collections::BTreeSet<uuid::Uuid> = members.into_iter().collect();
        self.scope = Some(self.resolve_exact_scope(&roster));
        self.exact_scope = Some(roster);
    }

    pub(super) fn resolve_exact_scope(
        &self,
        roster: &std::collections::BTreeSet<uuid::Uuid>,
    ) -> Vec<NodeKey> {
        let keys = roster
            .iter()
            .filter_map(|id| self.graph.get_node_key_by_id(*id));
        in_order(keys)
    }

    pub fn clear_scope(&mut self) {
        self.exact_scope = None;
        self.scope = None;
    }

    pub fn scope_members(&self) -> Option<Vec<uuid::Uuid>> {
        if let Some(roster) = &self.exact_scope {
            return Some(roster.iter().copied().collect());
        }
        self.scope.as_ref().map(|keys| {
            keys.iter()
                .filter_map(|&k| self.graph.get_node(k).map(|n| n.id))
                .collect()
        })
    }

    pub fn node_in_scope(&self, key: NodeKey) -> bool {
        self.scope_holds(key) && !self.fold_hides(key)
    }

    pub(crate) fn scope_holds(&self, key: NodeKey) -> bool {
        let scope = self.scope.as_ref();
        scope.is_none_or(|scope| scope.binary_search(&key).is_ok())
    }

    #[cfg(test)]
    pub(crate) fn zoom_at(&mut self, anchor: (f32, f32), factor: f32) {
        let mut camera = self.camera.shared();
        let zoom = self.clamp_zoom(camera.zoom * factor);
        camera.zoom_about(sceno::Vec2::new(anchor.0, anchor.1), zoom);
        self.camera.offset = (camera.offset.x, camera.offset.y);
        self.camera.zoom = camera.zoom;
    }

    pub fn screen_position_of(&self, node: NodeKey) -> Option<(f32, f32)> {
        let world = self.map_position(self.map_scene.focused(node)?)?;
        Some(
            self.camera
                .to_screen(kernel::geometry::PortablePoint::new(world.x, world.y)),
        )
    }

    pub fn world_position_of(&self, node: NodeKey) -> Option<PortablePoint> {
        if let Some(at) = self.map_scene.focus_position(node) {
            return Some(PortablePoint::new(at.x, at.y));
        }
        self.view
            .position_of(node)
            .map(|p| PortablePoint::new(p.x, p.y))
    }

    pub fn focused_screen_position(&self) -> Option<(f32, f32)> {
        self.screen_position_of(self.focused_key()?)
    }

    pub fn focused_world_position(&self) -> Option<(f32, f32)> {
        let p = self.map_position(self.map_scene.focused(self.focused_key()?)?)?;
        Some((p.x, p.y))
    }

    pub fn world_point_at(&self, screen: (f32, f32)) -> (f32, f32) {
        let p = self.camera.to_world(screen);
        (p.x, p.y)
    }

    pub fn screen_point_of(&self, world: (f32, f32)) -> (f32, f32) {
        self.camera
            .to_screen(kernel::geometry::PortablePoint::new(world.0, world.1))
    }

    pub fn node_body_rect(&self, key: NodeKey) -> Option<(f32, f32, f32, f32)> {
        let item = self.map_scene.reference(self.map_scene.focused(key)?);
        self.map_body_rect(self.map_frame()?, item)
    }

    /// Read the mounted body only while the requested item and frame still
    /// own it. A pool element may already have been lent to another item.
    pub fn map_body_rect(
        &self,
        stamp: scenery::FrameStamp,
        item: scenery::ItemRef,
    ) -> Option<super::camera_host::ScreenRect> {
        if self.render_gnodes_as_dom || self.map_frame()? != stamp {
            return None;
        }
        self.current_page(item)?;
        let id = item.id;
        let bounds = self.map_scene.view().item(id)?.bounds;
        let [x, y, w, h] = [
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.w,
            bounds.size.h,
        ];
        let Some(gnode) = self.seated_node(id) else {
            let on_screen =
                x + w > 0. && y + h > 0. && x < self.view_w as f32 && y < self.view_h as f32;
            return on_screen.then_some((x, y, x + w, y + h));
        };
        let anchor = (x + w * 0.5, y + h * 0.5);
        let hits = |x: f32, y: f32| self.node_document.hit_test(x, y) == Some(gnode);
        let step = (w.min(h) * 0.25).max(0.25);
        let rings = (w.max(h) / step).ceil() as i32;
        let seed = (0..=rings).find_map(|r| {
            (-r..=r)
                .flat_map(move |i| [(i, -r), (i, r), (-r, i), (r, i)])
                .map(|(i, j)| (anchor.0 + i as f32 * step, anchor.1 + j as f32 * step))
                .find(|&(x, y)| hits(x, y))
        })?;
        let reach = 2.0 * w.max(h) + step;
        let edge = |inside: f32, outside: f32, hit: &dyn Fn(f32) -> bool| {
            let (mut a, mut b) = (inside, outside);
            for _ in 0..32 {
                let m = 0.5 * (a + b);
                if hit(m) {
                    a = m;
                } else {
                    b = m;
                }
            }
            0.5 * (a + b)
        };
        let min_x = edge(seed.0, seed.0 - reach, &|x| hits(x, seed.1));
        let max_x = edge(seed.0, seed.0 + reach, &|x| hits(x, seed.1));
        let mid_x = 0.5 * (min_x + max_x);
        let min_y = edge(seed.1, seed.1 - reach, &|y| hits(mid_x, y));
        let max_y = edge(seed.1, seed.1 + reach, &|y| hits(mid_x, y));
        Some((min_x, min_y, max_x, max_y))
    }

    pub fn node_face_rect(&self, key: NodeKey) -> Option<(f32, f32, f32, f32)> {
        let id = self.map_scene.focused(key)?;
        let preview = self.map_preview();
        self.map_face_rect(preview.as_ref().unwrap_or(self.map_scene.view()), id)
    }

    pub(super) fn map_face_rect(
        &self,
        view: &scenery::SceneView,
        id: sceno::InstanceId,
    ) -> Option<super::camera_host::ScreenRect> {
        if !matches!(self.map_face(id)?, Face::Derived | Face::Favicon) {
            return None;
        }
        let bounds = view.item(id)?.bounds;
        let (x, y, w, h) = (
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.w,
            bounds.size.h,
        );
        let inset = (1. - FACE_INSET) * 0.5;
        Some((
            x + w * inset,
            y + h * inset,
            x + w - w * inset,
            y + h - h * inset,
        ))
    }

    pub(crate) fn screen_to_world(&self, screen: (f32, f32)) -> Point2D<f32> {
        let w = self.camera.to_world(screen);
        Point2D::new(w.x, w.y)
    }

    pub(crate) fn world_viewport(&self) -> Box2D<f32> {
        self.world_region(Box2D::new(
            Point2D::zero(),
            Point2D::new(self.view_w as f32, self.view_h as f32),
        ))
    }

    pub(crate) fn world_region(&self, screen: Box2D<f32>) -> Box2D<f32> {
        let (from, to) = (screen.min, screen.max);
        let corners = [
            self.screen_to_world((from.x, from.y)),
            self.screen_to_world((to.x, from.y)),
            self.screen_to_world((from.x, to.y)),
            self.screen_to_world((to.x, to.y)),
        ];
        let mut min = corners[0];
        let mut max = corners[0];
        for p in &corners[1..] {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
        Box2D::new(min, max)
    }

    pub fn set_view_follow(&mut self, on: bool) {
        self.follow = on;
    }

    pub fn view_follows(&self) -> bool {
        self.follow
    }

    pub(crate) fn follow_step(&mut self, dt: f32) -> bool {
        if !self.follow
            || self.physics_paused
            || self.drag.is_some()
            || self.map_gestures.is_pressed()
        {
            return false;
        }
        let Some(fit) = self.content_fit() else {
            return false;
        };
        let k = 1.0 - (-dt.max(0.0) / FOLLOW_EASE_SECONDS).exp();
        let (w, h) = (self.view_w as f32 / 2.0, self.view_h as f32 / 2.0);
        let (z, o) = (self.camera.zoom, self.camera.offset);
        let centre = ((w - o.0) / z, (h - o.1) / z);
        let goal = ((w - fit.offset.0) / fit.zoom, (h - fit.offset.1) / fit.zoom);
        let zoom = (z * (fit.zoom / z).powf(k)).clamp(SMALLEST_ZOOM, MAX_ZOOM);
        let centre = (
            centre.0 + (goal.0 - centre.0) * k,
            centre.1 + (goal.1 - centre.1) * k,
        );
        let offset = (w - centre.0 * zoom, h - centre.1 * zoom);
        let moved = (offset.0 - o.0).abs() > 0.01
            || (offset.1 - o.1).abs() > 0.01
            || (zoom - z).abs() > z * 1e-4;
        self.camera.zoom = zoom;
        self.camera.offset = offset;
        moved
    }

    pub fn layout_framing(&self, margin: f32) -> LayoutFraming {
        let (w, h) = (self.view_w as f32, self.view_h as f32);
        let view = self.world_viewport();
        let mut framing = LayoutFraming {
            view: [view.min.x, view.min.y, view.max.x, view.max.y],
            extent: [
                f32::INFINITY,
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::NEG_INFINITY,
            ],
            ..LayoutFraming::default()
        };
        for (_, p) in self.view.positions() {
            framing.nodes += 1;
            if !p.x.is_finite() || !p.y.is_finite() {
                framing.outside += 1;
                continue;
            }
            let e = &mut framing.extent;
            *e = [e[0].min(p.x), e[1].min(p.y), e[2].max(p.x), e[3].max(p.y)];
            let (x, y) = self
                .camera
                .to_screen(kernel::geometry::PortablePoint::new(p.x, p.y));
            if x < margin || y < margin || x > w - margin || y > h - margin {
                framing.outside += 1;
            }
        }
        if framing.extent[0] > framing.extent[2] {
            framing.extent = [0.0; 4];
        }
        framing
    }
}

#[cfg(test)]
#[path = "view/tests.rs"]
mod tests;
