use super::*;

impl Canvas {
    pub fn layout_strategy(&self) -> Option<&str> {
        self.active_strategy.as_deref()
    }

    pub fn set_layout_strategy(&mut self, id: Option<String>) {
        let reverting = id.is_none() && self.active_strategy.is_some();
        self.active_strategy = id;
        self.restored_score_hold = None;
        self.last_strategy_inputs = None;
        if self.active_strategy.is_some() {
            self.set_physics_paused_quietly(true);
        } else if reverting {
            self.strategy_positions = None;
            self.strategy_regions.clear();
            self.set_physics_paused_quietly(false);
        }
    }

    pub fn pick_layout_strategy(&mut self, id: Option<String>) {
        let was_playing = !self.physics_paused;
        let picking = id.is_some();
        self.set_layout_strategy(id);
        if picking {
            self.note_pick(was_playing);
        }
    }

    pub(crate) fn strategy_uses_focus(id: &str) -> bool {
        matches!(id, "radial.default" | "sets.default")
    }

    fn strategy_uses_url_grouping(id: &str) -> bool {
        matches!(
            id,
            "kanban.default" | "partition.default" | "mosaic.default"
        )
    }

    pub fn needs_strategy_recompute(
        &self,
        id: &str,
        w: u32,
        h: u32,
        focus: Option<NodeKey>,
    ) -> bool {
        let graph_stamp = self.strategy_graph_stamp();
        if let Some((sid, rev, url_groups, footprint)) = &self.restored_score_hold
            && sid.as_str() == id
            && *rev == graph_stamp
            && (!Self::strategy_uses_url_grouping(id)
                || *url_groups == self.graph.url_grouping_revision())
            && *footprint == self.strategy_footprint_revision
        {
            return false;
        }
        let focus = if Self::strategy_uses_focus(id) {
            focus
        } else {
            None
        };
        match &self.last_strategy_inputs {
            Some((sid, rev, url_groups, footprint, sw, sh, sfocus)) => {
                sid.as_str() != id
                    || *rev != graph_stamp
                    || (Self::strategy_uses_url_grouping(id)
                        && *url_groups != self.graph.url_grouping_revision())
                    || *footprint != self.strategy_footprint_revision
                    || *sw != w
                    || *sh != h
                    || *sfocus != focus
            },
            None => true,
        }
    }

    pub fn note_strategy_computed(&mut self, id: &str, w: u32, h: u32, focus: Option<NodeKey>) {
        let focus = if Self::strategy_uses_focus(id) {
            focus
        } else {
            None
        };
        self.last_strategy_inputs = Some((
            id.to_string(),
            self.strategy_graph_stamp(),
            self.graph.url_grouping_revision(),
            self.strategy_footprint_revision,
            w,
            h,
            focus,
        ));
        self.restored_score_hold = None;
    }

    pub fn strategy_extents(&self) -> HashMap<NodeKey, (f32, f32)> {
        self.graph
            .nodes()
            .map(|(key, _)| {
                let side = self.node_size(key);
                (key, (side, side))
            })
            .collect()
    }

    pub fn apply_strategy_positions(&mut self, positions: &[(NodeKey, PortablePoint)]) {
        if self.active_strategy.is_some() {
            self.strategy_positions = Some(positions.to_vec());
            if self.physics_paused {
                self.paused_positions = Some(positions.to_vec());
            }
            self.reset_frame_time();
            self.physics.seed(
                positions
                    .iter()
                    .map(|(k, p)| (*k, Point2D::new(p.x, p.y)))
                    .collect(),
            );
            self.adopt_settled(positions);
            self.sync_arrangement_roles();
            self.land_pick();
        }
    }

    pub fn preview_strategy_positions(&mut self, positions: &[(NodeKey, PortablePoint)]) {
        if self.active_strategy.is_some() {
            self.strategy_positions = Some(positions.to_vec());
            if self.physics_paused {
                self.paused_positions = Some(positions.to_vec());
            }
        }
    }

    pub fn restore_arrangement(&mut self) -> bool {
        if self.active_strategy.is_none() {
            return false;
        }
        let Some(positions) = self.strategy_positions.clone() else {
            return false;
        };
        self.set_physics_paused_quietly(true);
        self.apply_strategy_positions(&positions);
        self.apply_strategy_to_view();
        true
    }

    pub fn set_projection_score(&mut self, score: Option<sceno::Score>) {
        let had_marks = !self.projection_marks.is_empty();
        self.projection_marks.clear();
        self.projection_representations.clear();
        if let Some(score) = score.as_ref() {
            for item in &score.items {
                if item.source.adapter != crate::MERE_GRAPH_ADAPTER {
                    continue;
                }
                let Some(key) = uuid::Uuid::parse_str(&item.source.id)
                    .ok()
                    .and_then(|id| self.graph.get_node_key_by_id(id))
                else {
                    continue;
                };
                self.projection_representations
                    .entry(key)
                    .or_insert_with(|| item.representation.clone());
            }
        }
        self.projection_score = score;
        if had_marks {
            self.refresh_projection_bodies();
        }
    }

    pub fn projection_score(&self) -> Option<&sceno::Score> {
        self.projection_score.as_ref()
    }

    pub fn projection_representation(&self, key: NodeKey) -> Option<&sceno::Representation> {
        self.projection_representations.get(&key)
    }

    pub fn restore_projection_score(&mut self, score: sceno::Score) -> bool {
        self.set_projection_score(Some(score.clone()));
        if !matches!(score.arrangement, sceno::Arrangement::Spiral(_)) {
            return false;
        }
        let scene = scenomise::solve(&score);
        let mut faces: Vec<(NodeKey, f32)> = Vec::new();
        let positions: Vec<_> = scene
            .items
            .iter()
            .filter_map(|item| {
                let source = scene.sources.get(item.source.0 as usize)?;
                if source.adapter != crate::MERE_GRAPH_ADAPTER {
                    return None;
                }
                let id = uuid::Uuid::parse_str(&source.id).ok()?;
                let key = self.graph.get_node_key_by_id(id)?;
                if let Some(side) = footprint_face_side(&item.footprint) {
                    faces.push((key, side));
                }
                Some((
                    key,
                    PortablePoint::new(item.transform.translate.x, item.transform.translate.y),
                ))
            })
            .collect();
        if positions.is_empty() {
            return false;
        }
        self.active_strategy = Some("phyllotaxis.default".to_string());
        self.last_strategy_inputs = None;
        self.set_physics_paused_quietly(true);
        self.strategy_positions = Some(positions.clone());
        self.paused_positions = Some(positions.clone());
        self.reset_frame_time();
        self.physics.seed(
            positions
                .iter()
                .map(|(k, p)| (*k, Point2D::new(p.x, p.y)))
                .collect(),
        );
        for (key, side) in faces {
            if let Some(id) = self.member_of(key) {
                self.node_sizes.insert(id, side.clamp(16.0, 160.0));
            }
        }
        self.push_node_geometry();
        self.restored_score_hold = Some((
            "phyllotaxis.default".to_string(),
            self.strategy_graph_stamp(),
            self.graph.url_grouping_revision(),
            self.strategy_footprint_revision,
        ));
        true
    }

    pub fn refresh_community_cache(&mut self, strategy_id: &str) {
        if strategy_id == "kanban.community" || self.show_community_rings {
            self.ensure_community_fresh();
        }
    }

    pub(crate) fn ensure_community_fresh(&mut self) {
        let revision = self.graph.structural_input_key();
        if self.channels.community_is_fresh(&self.graph) {
            return;
        }
        let Some(wake) = self.offthread_wake.clone() else {
            self.channels.community(&self.graph);
            return;
        };
        if self.community_actor.is_none() {
            self.community_actor = Some(community_lane::CommunityActor::spawn(wake));
        }
        let snapshot = crate::signals::CommunitySnapshot::from_graph(&self.graph);
        if let Some(actor) = self.community_actor.as_mut() {
            actor.request(snapshot, revision);
        }
    }

    pub(crate) fn drain_community(&mut self) {
        let update = match self.community_actor.as_mut() {
            Some(actor) => actor.drain(),
            None => return,
        };
        let Some(update) = update else { return };
        if update.revision == self.graph.structural_input_key() {
            self.channels
                .offer_community(&self.graph, update.revision, update.clusters);
        }
    }

    pub fn community_runs(&self) -> u64 {
        self.channels.runs().community
    }

    pub fn channel_runs(&self) -> crate::signals::RegistryRuns {
        self.channels.runs()
    }

    pub fn community(&self) -> Option<&crate::signals::ClusterSet> {
        self.channels.community_held()
    }

    pub fn set_show_community_rings(&mut self, on: bool) {
        self.show_community_rings = on;
    }

    pub fn show_community_rings(&self) -> bool {
        self.show_community_rings
    }

    pub fn set_show_bridge_rings(&mut self, on: bool) {
        self.show_bridge_rings = on;
    }

    pub fn show_bridge_rings(&self) -> bool {
        self.show_bridge_rings
    }

    pub fn bridge_metric(&self) -> crate::signals::BridgeMetric {
        self.bridge_metric
    }

    pub fn set_bridge_metric(&mut self, metric: crate::signals::BridgeMetric) {
        if self.bridge_metric != metric {
            self.bridge_metric = metric;
            self.channels.forget_bridges();
        }
    }

    pub(crate) fn ensure_bridges_fresh(&mut self) {
        self.channels
            .bridges(&self.graph, self.bridge_metric, BRIDGE_THRESHOLD);
    }

    pub fn bridges(&self) -> Option<&crate::signals::BridgeNodes> {
        self.channels.bridges_held(self.bridge_metric)
    }

    pub(crate) fn refresh_weighted_edges(&mut self) {
        let revision = self.graph.structural_input_key();
        if self
            .weighted_edges_cache
            .as_ref()
            .is_none_or(|(r, _)| *r != revision)
        {
            self.weighted_edges_cache = Some((revision, dedup_edges_weighted(&self.graph)));
            self.weighted_edges_rebuilds += 1;
        }
    }

    #[cfg(test)]
    pub(crate) fn weighted_edges_rebuilds(&self) -> u64 {
        self.weighted_edges_rebuilds
    }

    pub fn set_cluster_by_affinity(&mut self, on: bool) {
        self.cluster_by_affinity = on;
    }

    pub fn cluster_by_affinity(&self) -> bool {
        self.cluster_by_affinity
    }

    pub fn apply_strategy_to_view(&mut self) {
        let Some(positions) = self.paused_positions.as_ref() else {
            return;
        };
        if self.physics_paused {
            for &(key, p) in positions {
                if self.graph.get_node(key).is_some() {
                    self.view.set_position(key, Point2D::new(p.x, p.y));
                }
            }
        }
    }
}

fn footprint_face_side(footprint: &sceno::Footprint) -> Option<f32> {
    match footprint {
        sceno::Footprint::Point => None,
        sceno::Footprint::Circle { radius } => Some(radius * 2.0),
        sceno::Footprint::Rect { size } => Some(size.w.max(size.h)),
        other => other.bounds().map(|b| b.size.w.max(b.size.h)),
    }
}

#[path = "strategy/affinity.rs"]
mod affinity;
