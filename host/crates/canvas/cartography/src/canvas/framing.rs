use super::*;

impl Canvas {
    pub fn fit_visible_on_next_frame(&mut self) {
        self.fit_visible_on_next_frame = true;
    }

    pub fn fit_visible(&mut self) -> bool {
        let mut points = self.framing_points(false);
        points.extend(self.fold_summary_centers());
        if let Some(region)=self.forme_region.as_ref().filter(|r|r.visible && r.cells.iter().any(|cell|self.graph.get_node_by_id(cell.member).is_some_and(|(key,_)|self.node_in_scope(key)))) {
            let [x,y,r,b]=region.bounds;
            points.extend([(x,y),(r,y),(r,b),(x,b)].map(|(x,y)|PortablePoint::new(x,y)));
        }
        self.frame_points(points)
    }

    pub fn fit_selection(&mut self) -> bool {
        self.frame_points(self.framing_points(true))
    }

    pub fn fit_route(&mut self) -> bool {
        let folds = self.fold_projections();
        let points = self
            .route_keys()
            .into_iter()
            .filter(|key| self.scope_holds(*key))
            .filter_map(|key| match folds.iter().find(|fold| fold.hides(key)) {
                Some(fold) => fold
                    .stand_in
                    .and_then(|key| self.world_position_of(key))
                    .or_else(|| fold.summary_center(|key| self.world_position_of(key))),
                None => self.world_position_of(key),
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
        self.graph
            .nodes()
            .filter_map(|(key, _)| {
                (self.scope_holds(key)
                    && !hidden.contains(&key)
                    && (!selected_only || self.selected.contains(&key)))
                .then(|| self.world_position_of(key))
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
        self.middle_and_zoom(pages.map(|(_, at)| PortablePoint::new(at.x, at.y)))
            .map_or(MIN_ZOOM, |(_, zoom)| zoom.min(MIN_ZOOM))
    }

    fn frame_points(&mut self, points: Vec<PortablePoint>) -> bool {
        let Some((middle, zoom)) = self.middle_and_zoom(points) else {
            return false;
        };
        let (w, h) = (self.view_w as f32, self.view_h as f32);
        self.follow = false;
        self.camera.zoom = zoom;
        self.camera.offset = (w * 0.5 - middle.0 * zoom, h * 0.5 - middle.1 * zoom);
        self.pan_velocity = (0.0, 0.0);
        true
    }

    fn middle_and_zoom(
        &self,
        points: impl IntoIterator<Item = PortablePoint>,
    ) -> Option<((f32, f32), f32)> {
        let projection = scene_paint::Camera {
            offset: (0.0, 0.0),
            zoom: 1.0,
            ..self.camera
        };
        let mut min = (f32::INFINITY, f32::INFINITY);
        let mut max = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        let mut any = false;
        for point in points {
            let p = projection.to_screen(point);
            if !p.0.is_finite() || !p.1.is_finite() {
                continue;
            }
            any = true;
            min = (min.0.min(p.0), min.1.min(p.1));
            max = (max.0.max(p.0), max.1.max(p.1));
        }
        if !any {
            return None;
        }
        const MARGIN: f32 = 160.0;
        let (w, h) = (self.view_w as f32, self.view_h as f32);
        let zoom = (w / (max.0 - min.0 + 2.0 * MARGIN))
            .min(h / (max.1 - min.1 + 2.0 * MARGIN))
            .clamp(SMALLEST_ZOOM, MAX_ZOOM);
        let middle = (min.0 * 0.5 + max.0 * 0.5, min.1 * 0.5 + max.1 * 0.5);
        Some((middle, zoom))
    }
}
