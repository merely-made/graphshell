use super::*;

impl Canvas {
    pub fn set_current_session(&mut self, session: u64) {
        self.graph.set_current_session(session);
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        let (new_w, new_h) = (width.max(1), height.max(1));
        self.camera.offset.0 += (new_w as f32 - self.view_w as f32) / 2.0;
        self.camera.offset.1 += (new_h as f32 - self.view_h as f32) / 2.0;
        self.view_w = new_w;
        self.view_h = new_h;
    }

    pub fn view_size(&self) -> (u32, u32) {
        (self.view_w, self.view_h)
    }

    pub fn recenter(&mut self) {
        self.camera.offset = (self.view_w as f32 / 2.0, self.view_h as f32 / 2.0);
        self.camera.zoom = 1.0;
    }

    pub fn fit_to_content(&mut self) {
        self.apply_strategy_to_view();
        match self.content_fit() {
            Some(fit) => {
                self.camera.zoom = fit.zoom;
                self.camera.offset = fit.offset;
            },
            None => self.recenter(),
        }
    }

    pub(crate) fn content_fit(&self) -> Option<CameraView> {
        let mut min = (f32::INFINITY, f32::INFINITY);
        let mut max = (f32::NEG_INFINITY, f32::NEG_INFINITY);
        let mut any = false;
        for (key, _node) in self.graph.nodes() {
            let Some(p) = self.view.position_of(key) else {
                continue;
            };
            if !p.x.is_finite() || !p.y.is_finite() {
                continue;
            }
            any = true;
            min = (min.0.min(p.x), min.1.min(p.y));
            max = (max.0.max(p.x), max.1.max(p.y));
        }
        if !any {
            return None;
        }
        const MARGIN: f32 = 160.0;
        let (w, h) = (self.view_w as f32, self.view_h as f32);
        let span_w = (max.0 - min.0) + MARGIN * 2.0;
        let span_h = (max.1 - min.1) + MARGIN * 2.0;
        let zoom = (w / span_w).min(h / span_h).clamp(SMALLEST_ZOOM, MAX_ZOOM);
        let center = ((min.0 + max.0) / 2.0, (min.1 + max.1) / 2.0);
        Some(CameraView {
            offset: (w / 2.0 - center.0 * zoom, h / 2.0 - center.1 * zoom),
            zoom,
        })
    }

    pub fn graph_visible(&self) -> bool {
        self.graph.nodes().next().is_none()
            || self
                .view
                .cull_aabb(self.world_viewport())
                .into_iter()
                .next()
                .is_some()
    }

    pub fn has_nodes(&self) -> bool {
        self.graph.nodes().next().is_some()
    }

    pub fn is_settling(&self) -> bool {
        self.physics.is_settling()
    }

    pub fn physics_tick_demand(&self) -> (bool, u32) {
        self.physics.tick_demand()
    }

    pub fn offload_physics(&mut self, wake: armillary::Wake) {
        self.offthread_wake = Some(wake.clone());
        #[cfg(feature = "physics-engine")]
        self.physics.offload(self.stepping.counting(wake));
        #[cfg(not(feature = "physics-engine"))]
        let _ = wake;
    }

    pub fn park_physics(&mut self) {
        self.reset_frame_time();
        self.physics.halt();
    }

    pub fn set_node_favicon(&mut self, url: &str, image: kernel::types::ImageRef) -> bool {
        let Some(key) = self.graph.get_node_by_url(url).map(|(k, _)| k) else {
            return false;
        };
        self.favicon_at_key(key, image)
    }

    pub fn set_node_favicon_for(
        &mut self,
        member: uuid::Uuid,
        image: kernel::types::ImageRef,
    ) -> bool {
        let Some(key) = self.graph.get_node_key_by_id(member) else {
            return false;
        };
        self.favicon_at_key(key, image)
    }

    fn favicon_at_key(&mut self, key: NodeKey, image: kernel::types::ImageRef) -> bool {
        matches!(
            kernel::graph::apply::apply_graph_delta(
                &mut self.graph,
                kernel::graph::apply::GraphDelta::SetNodeImage {
                    key,
                    role: kernel::types::ImageRole::Favicon,
                    image,
                },
            ),
            kernel::graph::apply::GraphDeltaResult::NodeMetadataUpdated(true)
        )
    }

    pub fn set_node_title(&mut self, url: &str, title: String) -> bool {
        let Some(key) = self.graph.get_node_by_url(url).map(|(k, _)| k) else {
            return false;
        };
        self.title_at_key(key, title)
    }

    pub fn set_node_title_for(&mut self, member: uuid::Uuid, title: String) -> bool {
        let Some(key) = self.graph.get_node_key_by_id(member) else {
            return false;
        };
        self.title_at_key(key, title)
    }

    pub fn set_node_body_for(&mut self, member: uuid::Uuid, body: Option<String>) -> bool {
        let Some(key) = self.graph.get_node_key_by_id(member) else {
            return false;
        };
        matches!(
            kernel::graph::apply::apply_graph_delta(
                &mut self.graph,
                kernel::graph::apply::GraphDelta::SetNodeBody { key, body },
            ),
            kernel::graph::apply::GraphDeltaResult::NodeMetadataUpdated(true)
        )
    }

    pub fn set_node_nested_for(
        &mut self,
        member: uuid::Uuid,
        nested: Option<kernel::graph::LogId>,
    ) -> bool {
        let Some(key) = self.graph.get_node_key_by_id(member) else {
            return false;
        };
        matches!(
            kernel::graph::apply::apply_graph_delta(
                &mut self.graph,
                kernel::graph::apply::GraphDelta::SetNodeNested { key, nested },
            ),
            kernel::graph::apply::GraphDeltaResult::NodeMetadataUpdated(true)
        )
    }

    fn title_at_key(&mut self, key: NodeKey, title: String) -> bool {
        let updated = matches!(
            kernel::graph::apply::apply_graph_delta(
                &mut self.graph,
                kernel::graph::apply::GraphDelta::SetNodeTitle { key, title },
            ),
            kernel::graph::apply::GraphDeltaResult::NodeMetadataUpdated(true)
        );
        if updated {
            self.reconcile_derived();
        }
        updated
    }

    pub fn set_node_mime_hint(&mut self, url: &str, mime_hint: Option<String>) -> bool {
        let Some(key) = self.graph.get_node_by_url(url).map(|(k, _)| k) else {
            return false;
        };
        self.mime_hint_at_key(key, mime_hint)
    }

    pub fn set_node_mime_hint_for(
        &mut self,
        member: uuid::Uuid,
        mime_hint: Option<String>,
    ) -> bool {
        let Some(key) = self.graph.get_node_key_by_id(member) else {
            return false;
        };
        self.mime_hint_at_key(key, mime_hint)
    }

    fn mime_hint_at_key(&mut self, key: NodeKey, mime_hint: Option<String>) -> bool {
        matches!(
            kernel::graph::apply::apply_graph_delta(
                &mut self.graph,
                kernel::graph::apply::GraphDelta::SetNodeMimeHint { key, mime_hint },
            ),
            kernel::graph::apply::GraphDeltaResult::NodeMetadataUpdated(true)
        )
    }

    pub fn set_node_content_for(
        &mut self,
        member: uuid::Uuid,
        content: Option<kernel::graph::ContentHash>,
    ) -> bool {
        let Some(key) = self.graph.get_node_key_by_id(member) else {
            return false;
        };
        matches!(
            kernel::graph::apply::apply_graph_delta(
                &mut self.graph,
                kernel::graph::apply::GraphDelta::SetNodeContent { key, content },
            ),
            kernel::graph::apply::GraphDeltaResult::NodeMetadataUpdated(true)
        )
    }

    pub fn set_node_thumbnail(
        &mut self,
        member: uuid::Uuid,
        image: kernel::types::ImageRef,
    ) -> bool {
        let Some((key, _)) = self.graph.get_node_by_id(member) else {
            return false;
        };
        matches!(
            kernel::graph::apply::apply_graph_delta(
                &mut self.graph,
                kernel::graph::apply::GraphDelta::SetNodeImage {
                    key,
                    role: kernel::types::ImageRole::Preview,
                    image,
                },
            ),
            kernel::graph::apply::GraphDeltaResult::NodeMetadataUpdated(true)
        )
    }
}

#[path = "lifecycle/construction.rs"]
mod construction;

#[path = "lifecycle/reconcile.rs"]
mod reconcile;

#[path = "lifecycle/refresh.rs"]
mod refresh;
