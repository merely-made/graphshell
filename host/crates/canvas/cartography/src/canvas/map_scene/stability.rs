//! Adapt the live Map to dense solver input only for a spatial edit. Dense
//! row numbers never escape this operation, or replace mounted item IDs.
use super::*;
use crate::canvas::fold_projection::FoldProjection;
use euclid::default::Point2D;
use sceno::{Fold, Hold, StandIn, Vec2};
use scenograph::IncrementalPlacementSettings;
use scenomise::Relaxation;
use std::collections::{BTreeMap, HashSet};

#[derive(Default)]
pub(super) struct Settings {
    pub placement: IncrementalPlacementSettings,
    pub relaxation: Relaxation,
    pub focus: scenograph::FocusSettings,
    pub motion: scenotime::ReturnMotionSettings,
}

pub(super) struct Layout {
    pub(super) scene: Scene,
    pub(super) instances: Vec<InstanceId>,
    pages: HashMap<NodeKey, InstanceId>,
    pub(super) roles: Vec<(InstanceId, Hold)>,
    before: Vec<Vec2>,
}

impl Canvas {
    pub fn set_map_placement(
        &mut self,
        settings: IncrementalPlacementSettings,
        relaxation: Relaxation,
    ) {
        self.map_scene.settings.placement = settings.sanitized();
        self.map_scene.settings.relaxation = relaxation;
    }

    pub(super) fn edit_layout(
        &self,
        local: Option<(NodeKey, &[NodeKey], &HashSet<NodeKey>)>,
        folds: &[FoldProjection],
    ) -> Layout {
        let mut scene = Scene::new();
        let mut instances = Vec::new();
        let mut pages = HashMap::new();
        let mut roles = Vec::new();
        let mut before = Vec::new();
        let map = &self.map_scene;
        let settings = &map.settings.placement;
        let area = local.and_then(|(anchor, new, _)| {
            let at = self.view.position_of(anchor)?;
            let size = new
                .iter()
                .map(|&key| self.node_size(key))
                .fold(self.node_size(anchor).max(16.), f32::max);
            let rings = (new.len() as f32 / settings.candidate_sectors.max(1) as f32).ceil();
            Some((
                at,
                (size + settings.item_gap) * (2. + rings + settings.penalty.active_horizon),
                new,
            ))
        });
        let folds_present = !folds.is_empty();
        for (id, page, _) in map.described_items() {
            if local.is_some_and(|(_, _, pending)| !pending.is_empty() && pending.contains(&page))
                && !folds.iter().any(|fold| fold.members.contains(&page))
            {
                continue;
            }
            let at = self.view.position_of(page).unwrap_or_default();
            let size = self.node_size(page);
            if let Some((center, reach, new)) = area
                && !folds_present
                && !map.projected(id)
                && (at.x - center.x).abs().max((at.y - center.y).abs()) > reach + size
                && !new.contains(&page)
            {
                continue;
            }
            let mut item = map.snapshot.tables.items[id.0 as usize]
                .as_ref()
                .unwrap()
                .clone();
            if let Some(o) = map.occurrence(id) {
                item.visible = o.visible();
                if let Some(at) = o.position() {
                    item.transform.translate = at;
                }
            } else {
                item.visible = true;
                item.transform = Transform2::translation(at.x, at.y);
                // The incremental solver uses radial clearance. A square's
                // corners extend beyond its inscribed disc.
                item.footprint = Footprint::Circle {
                    radius: size * std::f32::consts::FRAC_1_SQRT_2,
                };
            }
            scene.sources.push(
                map.snapshot.tables.sources[item.source.0 as usize]
                    .as_ref()
                    .unwrap()
                    .clone(),
            );
            item.source = SourceIx((scene.sources.len() - 1) as u32);
            let dense = InstanceId(instances.len() as u32);
            before.push(item.transform.translate);
            instances.push(id);
            if map.primary(page) == Some(id) {
                pages.insert(page, dense);
            }
            scene.items.push(item);
        }
        let held = self.roles_of(pages.keys().copied());
        for (index, &id) in instances.iter().enumerate() {
            let role = map.occurrence(id).map(|o| o.hold()).unwrap_or_else(|| {
                match held[&map.page(id).unwrap()] {
                    seiche::Role::Anchored => Hold::Anchored,
                    seiche::Role::Pinned => Hold::Pinned,
                    seiche::Role::Seeded => Hold::Seeded,
                }
            });
            roles.push((InstanceId(index as u32), role));
        }
        for fold in folds {
            let members = fold
                .members
                .iter()
                .filter_map(|page| pages.get(page).copied())
                .collect();
            let stand_in = fold
                .stand_in
                .map(|page| StandIn::Member(pages[&page]))
                .unwrap_or(StandIn::Summary {
                    label: fold.label.clone(),
                });
            scene.folds.push(Fold {
                members,
                stand_in,
                label: fold.label.clone(),
                rule: None,
                boundary: None,
            });
        }
        for &(a, b) in self.unfolded_topology().iter() {
            if let (Some(&from), Some(&to)) = (pages.get(&a), pages.get(&b)) {
                scene.relations.push(sceno::RoutedRelation {
                    from,
                    to,
                    space: Scene::WORLD,
                    points: vec![],
                    kind: None,
                    weight: None,
                    form: Default::default(),
                    marks: Default::default(),
                    link_key: None,
                    strength: None,
                });
            }
        }
        Layout {
            scene,
            instances,
            pages,
            roles,
            before,
        }
    }

    pub(super) fn accept_edit(&mut self, layout: &Layout, arrived: &[NodeKey]) {
        let mut seeds = Vec::new();
        for ((item, &id), &before) in layout
            .scene
            .items
            .iter()
            .zip(&layout.instances)
            .zip(&layout.before)
        {
            let Some(page) = self.map_scene.page(id) else {
                continue;
            };
            let p = item.transform.translate;
            if p == before && !arrived.contains(&page) {
                continue;
            }
            let at = Point2D::new(p.x, p.y);
            if self.map_scene.move_copy(id, at) {
                continue;
            }
            self.view.set_position(page, at);
            seeds.push((page, at));
        }
        if !seeds.is_empty() {
            let changed: HashMap<_, _> = seeds.iter().copied().collect();
            for held in [&mut self.paused_positions, &mut self.strategy_positions]
                .into_iter()
                .flatten()
            {
                for (page, at) in held {
                    if let Some(p) = changed.get(page) {
                        *at = kernel::geometry::PortablePoint::new(p.x, p.y);
                    }
                }
            }
            self.physics.seed(seeds);
        }
    }

    pub(in crate::canvas) fn place_arrivals(
        &mut self,
        origin: Option<NodeKey>,
        arrived: &[NodeKey],
    ) {
        if arrived.is_empty() {
            return;
        }
        let mut incoming: HashSet<_> = arrived.iter().copied().collect();
        let mut attached = HashMap::new();
        if origin.is_none() {
            for &(a, b) in self.unfolded_topology().iter() {
                match (incoming.contains(&a), incoming.contains(&b)) {
                    (false, true) => {
                        attached.entry(b).or_insert(a);
                    },
                    (true, false) => {
                        attached.entry(a).or_insert(b);
                    },
                    _ => {},
                }
            }
        }
        let fallback = origin
            .or_else(|| {
                self.selected
                    .iter()
                    .copied()
                    .filter(|k| !incoming.contains(k))
                    .min()
            })
            .or_else(|| {
                self.graph
                    .nodes()
                    .map(|(k, _)| k)
                    .find(|k| !incoming.contains(k))
            })
            .unwrap_or(arrived[0]);
        let mut groups: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for &page in &incoming {
            let parent = origin.or_else(|| attached.get(&page).copied());
            let anchor = parent.unwrap_or(fallback);
            if anchor != page {
                groups
                    .entry((parent.is_none(), anchor))
                    .or_default()
                    .push(page);
            } else {
                self.view.set_position(page, Point2D::zero());
                self.physics.seed(vec![(page, Point2D::zero())]);
            }
        }
        incoming.remove(&fallback);
        for ((fixed, anchor), mut new) in groups {
            new.sort_unstable();
            for page in &new {
                incoming.remove(page);
            }
            let mut layout =
                self.edit_layout(Some((anchor, &new, &incoming)), &self.fold_projections());
            let Some(&parent) = layout.pages.get(&anchor) else {
                continue;
            };
            let neighbors: Vec<_> = new
                .iter()
                .filter_map(|k| layout.pages.get(k).copied())
                .collect();
            if fixed {
                let fresh: HashSet<_> = neighbors.iter().copied().collect();
                for (id, role) in &mut layout.roles {
                    if !fresh.contains(id) {
                        *role = Hold::Pinned;
                    }
                }
            }
            let settings = &self.map_scene.settings;
            scenomise::place_neighbors(
                &mut layout.scene,
                parent,
                &neighbors,
                &layout.roles,
                &settings.placement,
                &settings.relaxation,
            );
            self.accept_edit(&layout, &new);
        }
    }

    pub(in crate::canvas) fn clear_fold_corridor(&mut self, projection: &FoldProjection) -> bool {
        let folds = self.fold_projections();
        let Some(index) = folds.iter().position(|f| f.fold_id == projection.fold_id) else {
            return false;
        };
        let mut layout = self.edit_layout(None, &folds);
        let bindings = self.map_scene.focus_bindings(&layout);
        let settings = &self.map_scene.settings;
        let result = if let Some(session) = &mut self.map_scene.spatial.session {
            session.expand_fold_in_focus(
                &mut layout.scene,
                &bindings,
                index,
                &layout.roles,
                &settings.placement,
                &settings.relaxation,
                &mut Vec::new(),
            )
        } else {
            scenomise::unfold_corridor(
                &mut layout.scene,
                index,
                &layout.roles,
                &settings.placement,
                &settings.relaxation,
            )
        };
        if result.is_err() {
            return false;
        }
        self.map_scene.spatial.refresh();
        self.accept_edit(&layout, &[]);
        true
    }
}
