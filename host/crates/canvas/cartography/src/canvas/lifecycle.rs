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
        let zoom = (w / span_w).min(h / span_h).clamp(MIN_ZOOM, MAX_ZOOM);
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

    pub(crate) fn reconcile_derived(&mut self) {
        if self.channels.bind_graph(&self.graph) {
            self.forget_graph_models();
            self.graph_view_epoch = self
                .graph_view_epoch
                .checked_add(1)
                .expect("Canvas epoch exhausted");
        }
        let retired = self.reconcile_member_lifetimes();
        self.described_keys.reconcile(&self.graph);
        let nodes: Vec<(NodeKey, Point2D<f32>)> = self
            .graph
            .nodes()
            .map(|(key, _node)| (key, Point2D::zero()))
            .collect();
        let memberships_retired = !retired.is_empty();
        self.physics.sync_nodes_retiring(nodes, retired);
        self.physics.sync_edge_topology(self.controller_topology());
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
        self.rebuild_coupling_forces();
        if self.physics_forces_are_graph_bound() {
            self.rebuild_law_forces();
        }
        self.rebuild_node_document();
        self.resync_view_to_graph();
        if memberships_retired {
            self.sync_arrangement_roles();
        }
        self.push_node_geometry();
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
        self.view.set_edges(dedup_edges(&self.graph));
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
        self.physics.offload(wake);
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

#[path = "lifecycle/refresh.rs"]
mod refresh;
