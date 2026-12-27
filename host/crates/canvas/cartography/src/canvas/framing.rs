use super::*;

impl Canvas {
    pub fn fit_visible_on_next_frame(&mut self) {
        self.fit_visible_on_next_frame = true;
    }

    pub fn fit_visible(&mut self) -> bool {
        let mut points = self.framing_points(false);
        points.extend(self.fold_summary_centers());
        if let Some(region) = self.forme_region.as_ref().filter(|r| {
            r.visible
                && r.cells.iter().any(|cell| {
                    self.graph
                        .get_node_by_id(cell.member)
                        .is_some_and(|(key, _)| self.node_in_scope(key))
                })
        }) {
            let [x, y, r, b] = region.bounds;
            points.extend([(x, y), (r, y), (r, b), (x, b)].map(|(x, y)| PortablePoint::new(x, y)));
        }
        self.frame_points(points)
    }

    pub fn fit_selection(&mut self) -> bool {
        self.frame_points(self.framing_points(true))
    }

    pub fn fit_route(&mut self) -> bool {
        let folds = self.fold_projections();
        let points = self
            .route
            .iter()
            .flat_map(|r| &r.members)
            .filter_map(|&member| match self.route_endpoint(member, &folds)? {
                map_scene::RouteEndpoint::Item(id) => self.map_position(id),
                map_scene::RouteEndpoint::Summary(summary) => Some(summary),
            })
            .collect();
        self.frame_points(points)
    }

    pub fn can_fit_selection(&self) -> bool {
        self.selected.iter().any(|&key| {
            self.node_in_scope(key)
                && self
                    .world_position_of(key)
                    .is_some_and(|p| p.x.is_finite() && p.y.is_finite())
        })
    }

    fn framing_points(&self, selected_only: bool) -> Vec<PortablePoint> {
        let hidden = self.fold_hidden_keys();
        self.map_scene
            .described_items()
            .filter_map(|(id, key, _)| {
                (self.scope_holds(key)
                    && !hidden.contains(&key)
                    && (!selected_only
                        || self.selected.contains(&key) && self.map_scene.focused(key) == Some(id)))
                .then(|| self.map_position(id))
                .flatten()
            })
            .collect()
    }

    pub(crate) fn clamp_zoom(&self, zoom: f32) -> f32 {
        let floor = if zoom < MIN_ZOOM {
            self.min_zoom()
        } else {
            MIN_ZOOM
        };
        zoom.clamp(floor, MAX_ZOOM)
    }

    pub(crate) fn min_zoom(&self) -> f32 {
        let pages = self.view.positions();
        self.fitted_camera(pages.map(|(_, at)| PortablePoint::new(at.x, at.y)))
            .map_or(MIN_ZOOM, |camera| camera.zoom.min(MIN_ZOOM))
    }

    fn frame_points(&mut self, points: Vec<PortablePoint>) -> bool {
        let Some(fit) = self.fitted_camera(points) else {
            return false;
        };
        self.follow = false;
        self.camera.zoom = fit.zoom;
        self.camera.offset = fit.offset;
        self.map_gestures.stop_glide();
        true
    }

    pub(super) fn fitted_camera(
        &self,
        points: impl IntoIterator<Item = PortablePoint>,
    ) -> Option<CameraView> {
        let fit = scenery::fit_points(
            &self.camera.shared(),
            sceno::Size2::new(self.view_w as f32, self.view_h as f32),
            points.into_iter().map(|p| sceno::Vec2::new(p.x, p.y)),
            &scenery::FitSettings::map(),
        )?;
        Some(CameraView {
            offset: (fit.offset.x, fit.offset.y),
            zoom: fit.zoom,
        })
    }
}
