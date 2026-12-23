use std::sync::Arc;

use super::*;

#[derive(Debug, Default)]
pub(crate) struct WeightedEdges {
    read_from: Option<kernel::graph::GraphInputKey>,
    rows: Arc<[(NodeKey, NodeKey, u32)]>,
}

impl Canvas {
    pub(crate) fn weighted_edges(&self) -> Arc<[(NodeKey, NodeKey, u32)]> {
        let mut held = self.weighted_edges.borrow_mut();
        let key = self.graph.structural_input_key();
        if held.read_from.replace(key) != Some(key) {
            held.rows = dedup_edges_weighted(&self.graph).into();
        }
        Arc::clone(&held.rows)
    }

    #[allow(clippy::type_complexity)]
    pub fn minimap_geometry(
        &self,
    ) -> (
        Vec<(uuid::Uuid, (f32, f32), bool, f32)>,
        Vec<((f32, f32), (f32, f32), f32)>,
    ) {
        let nodes = self
            .view
            .positions()
            .filter_map(|(key, p)| {
                self.graph
                    .get_node(key)
                    .map(|node| (node.id, (p.x, p.y), self.selected.contains(&key), 1.0))
            })
            .collect();
        let edges = self
            .held_links()
            .pairs()
            .filter_map(|(a, b)| {
                let (a, b) = (self.view.position_of(a)?, self.view.position_of(b)?);
                Some(((a.x, a.y), (b.x, b.y), 1.0))
            })
            .collect();
        (nodes, edges)
    }

    #[allow(clippy::type_complexity)]
    pub fn gloss_geometry(
        &self,
        positions: &HashMap<NodeKey, PortablePoint>,
    ) -> (
        Vec<(uuid::Uuid, (f32, f32), bool, f32)>,
        Vec<((f32, f32), (f32, f32), f32)>,
        Vec<((f32, f32), f32, [f32; 4])>,
    ) {
        let scoped: Option<&HashSet<NodeKey>> =
            (self.gloss_scope_selection && !self.selected.is_empty()).then_some(&self.selected);
        let in_scope = |key: &NodeKey| scoped.is_none_or(|s| s.contains(key));
        let size_factor = |key: &NodeKey| -> f32 {
            if self.gloss_size_by_importance {
                0.7 + self
                    .channels
                    .importance_held(self.importance_metric)
                    .and_then(|weights| weights.get(key).copied())
                    .unwrap_or(0.0)
                    * 1.2
            } else {
                1.0
            }
        };
        let nodes = positions
            .iter()
            .filter(|(key, _)| in_scope(key))
            .filter_map(|(&key, p)| {
                self.graph.get_node(key).map(|node| {
                    (
                        node.id,
                        (p.x, p.y),
                        self.selected.contains(&key),
                        size_factor(&key),
                    )
                })
            })
            .collect();
        let held = self.held_links();
        let edges = self
            .weighted_edges()
            .iter()
            .filter_map(|&(a, b, weight)| {
                if !in_scope(&a) || !in_scope(&b) {
                    return None;
                }
                if !held.joins(a, b) {
                    return None;
                }
                let pa = positions.get(&a)?;
                let pb = positions.get(&b)?;
                Some(((pa.x, pa.y), (pb.x, pb.y), weight as f32))
            })
            .collect();
        let mut rings: Vec<((f32, f32), f32, [f32; 4])> = Vec::new();
        let mut cluster_index = 0usize;
        for overlay in &self.gloss_overlays {
            match overlay {
                crate::signals::Overlay::ClusterHalo { members, .. } => {
                    let c = cluster_color(cluster_index);
                    cluster_index += 1;
                    let color = [c.r, c.g, c.b, GLOSS_CLUSTER_RING_ALPHA];
                    for member in members {
                        if in_scope(member) {
                            if let Some(p) = positions.get(member) {
                                rings.push(((p.x, p.y), GLOSS_CLUSTER_RING_FACTOR, color));
                            }
                        }
                    }
                },
                crate::signals::Overlay::BridgeEmphasis { node, .. } => {
                    if in_scope(node) {
                        if let Some(p) = positions.get(node) {
                            rings.push((
                                (p.x, p.y),
                                GLOSS_BRIDGE_RING_FACTOR,
                                GLOSS_BRIDGE_RING_RGBA,
                            ));
                        }
                    }
                },
                _ => {},
            }
        }
        (nodes, edges, rings)
    }

    pub fn gloss_strategy(&self) -> Option<&str> {
        self.gloss_strategy.as_deref()
    }

    pub fn set_gloss_strategy(&mut self, id: Option<String>) {
        self.gloss_strategy = id;
        self.gloss_cache_inputs = None;
        self.gloss_positions = None;
        self.gloss_overlays.clear();
    }

    pub fn gloss_needs_recompute(&self, w: u32, h: u32) -> bool {
        let Some(id) = &self.gloss_strategy else {
            return false;
        };
        if id == "kanban.default" {
            return true;
        }
        let focus = Self::strategy_uses_focus(id)
            .then(|| self.focused_key())
            .flatten();
        match &self.gloss_cache_inputs {
            Some((sid, rev, sw, sh, rings, bridges, scope, sfocus)) => {
                sid != id
                    || *rev != self.graph.structural_input_key()
                    || *sw != w
                    || *sh != h
                    || *rings != self.show_community_rings
                    || *bridges != self.show_bridge_rings
                    || *scope != self.gloss_scope_keys()
                    || *sfocus != focus
            },
            None => true,
        }
    }

    pub fn gloss_scope_keys(&self) -> Option<Vec<NodeKey>> {
        if self.gloss_scope_selection && !self.selected.is_empty() {
            let mut keys: Vec<NodeKey> = self.selected.iter().copied().collect();
            keys.sort();
            Some(keys)
        } else {
            None
        }
    }

    pub fn set_gloss_positions(
        &mut self,
        positions: Vec<(NodeKey, PortablePoint)>,
        overlays: Vec<crate::signals::Overlay>,
        w: u32,
        h: u32,
    ) {
        self.gloss_positions = Some(positions.into_iter().collect());
        self.gloss_overlays = overlays;
        if let Some(id) = self.gloss_strategy.clone() {
            let focus = Self::strategy_uses_focus(&id)
                .then(|| self.focused_key())
                .flatten();
            self.gloss_cache_inputs = Some((
                id,
                self.graph.structural_input_key(),
                w,
                h,
                self.show_community_rings,
                self.show_bridge_rings,
                self.gloss_scope_keys(),
                focus,
            ));
        }
    }

    #[allow(clippy::type_complexity)]
    pub fn gloss_geometry_cached(
        &self,
    ) -> (
        Vec<(uuid::Uuid, (f32, f32), bool, f32)>,
        Vec<((f32, f32), (f32, f32), f32)>,
        Vec<((f32, f32), f32, [f32; 4])>,
    ) {
        match &self.gloss_positions {
            Some(positions) => self.gloss_geometry(positions),
            None => (Vec::new(), Vec::new(), Vec::new()),
        }
    }

    pub fn set_gloss_scope_selection(&mut self, on: bool) {
        self.gloss_scope_selection = on;
    }

    pub fn gloss_scope_selection(&self) -> bool {
        self.gloss_scope_selection
    }

    pub fn set_gloss_size_by_importance(&mut self, on: bool) {
        self.gloss_size_by_importance = on;
    }

    pub fn gloss_size_by_importance(&self) -> bool {
        self.gloss_size_by_importance
    }
}
