//! Keep one running controller. A summary borrows a member's Seiche key,
//! never the member's position; the hidden pages ride at their saved offsets.
use super::*;
use euclid::default::{Point2D, Vector2D};
use sceneshifter::{Bodies, BodyId, Keys, SceneBodies};

#[derive(Default)]
pub(super) struct FoldMotion {
    pub(super) body_of: HashMap<NodeKey, NodeKey>,
    riders: Vec<(NodeKey, NodeKey, Vector2D<f32>)>,
    centers: Vec<(NodeKey, Point2D<f32>)>,
}

impl Canvas {
    pub(in crate::canvas) fn sync_fold_motion(&mut self) {
        let folds = self.fold_projections();
        let previous = std::mem::take(&mut self.map_scene.fold_motion);
        if previous.body_of.is_empty() && folds.is_empty() {
            return;
        }
        let mut retired: Vec<_> = previous.centers.iter().map(|&(key, _)| key).collect();
        if folds.is_empty() {
            let nodes = self
                .graph
                .nodes()
                .map(|(k, _)| (k, self.view.position_of(k).unwrap_or_default()))
                .collect();
            self.physics.sync_nodes_retiring(nodes, retired);
            self.push_links();
        } else {
            let layout = self.edit_layout(None, &folds);
            let leaders: Vec<_> = folds
                .iter()
                .map(|fold| {
                    fold.stand_in
                        .unwrap_or_else(|| *fold.members.first().unwrap())
                })
                .collect();
            let keys: Vec<_> = layout
                .instances
                .iter()
                .map(|id| self.map_scene.page(*id).unwrap())
                .collect();
            let pages = keys.clone();
            let body_keys = Keys::Supplied(Box::new(move |id| match id {
                BodyId::Item(id) => pages[id.0 as usize],
                BodyId::Fold(fold) => leaders[fold.0 as usize],
            }));
            let snapshot = SceneSnapshot::from_dense(
                self.map_scene.snapshot.epoch,
                self.map_scene.snapshot.revision,
                layout.scene,
            )
            .expect("well-formed fold layout");
            let bodies = Bodies::from_tables(&snapshot.tables, body_keys, &SceneBodies);
            let mut motion = FoldMotion::default();
            let mut nodes = Vec::new();
            for (id, body) in bodies.iter() {
                let home = Point2D::new(body.home.x, body.home.y);
                if matches!(id, BodyId::Fold(_)) {
                    motion.centers.push((body.key, home));
                    retired.push(body.key);
                }
                nodes.push((body.key, home));
            }
            for id in bodies.riders() {
                let (carrier, offset) = bodies.carrier(id).unwrap();
                let key = keys[id.0 as usize];
                let leader = bodies.key(carrier).unwrap();
                motion.body_of.insert(key, leader);
                motion
                    .riders
                    .push((key, leader, Vector2D::new(offset.x, offset.y)));
            }
            for fold in &folds {
                if let Some(leader) = fold.stand_in {
                    for key in fold.hidden() {
                        motion.body_of.insert(key, leader);
                    }
                }
            }
            self.map_scene.fold_motion = motion;
            self.physics.sync_nodes_retiring(nodes, retired);
            self.physics.sync_edges(bodies.links().to_vec());
        }
        self.push_node_geometry();
        self.sync_arrangement_roles();
        self.reset_frame_time();
    }

    pub(in crate::canvas) fn prepare_summary_step(&mut self) {
        for &(key, at) in &self.map_scene.fold_motion.centers {
            self.view.set_position(key, at);
        }
    }

    pub(in crate::canvas) fn carry_summary_riders(&mut self) {
        let motion = &mut self.map_scene.fold_motion;
        if motion.centers.is_empty() {
            return;
        }
        for (key, at) in &mut motion.centers {
            if let Some(center) = self.view.position_of(*key) {
                *at = center;
            }
        }
        for &(page, body, by) in &motion.riders {
            if let Some((_, center)) = motion.centers.iter().find(|(key, _)| *key == body) {
                self.view.set_position(page, *center + by);
            }
        }
    }

    pub(in crate::canvas) fn folded_topology(&self) -> seiche::EdgeTopology {
        let map = &self.map_scene.fold_motion.body_of;
        let links = self.unfolded_topology();
        if map.is_empty() {
            return links;
        }
        let end = |key| map.get(&key).copied().unwrap_or(key);
        let mut seen = std::collections::HashSet::new();
        links
            .iter()
            .filter_map(|&(from, to)| {
                let (a, b) = (end(from), end(to));
                (a != b && seen.insert((a.min(b), a.max(b)))).then_some((a, b))
            })
            .collect()
    }
}
