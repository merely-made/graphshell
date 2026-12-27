use incipit::forme::GraphMemberId;
use kernel::geometry::PortablePoint;

use super::Canvas;
use pandect::{CartographyGeometry, SavedMosaic, SavedRegion};
use super::mosaic::MosaicState;

impl Canvas {
    pub(crate) fn saved_seed(&self) -> Option<Vec<(GraphMemberId, (f32, f32))>> {
        let saved = self.grammar.seed_book().saved()?;
        Some(
            saved
                .iter()
                .filter_map(|(key, at)| Some((self.graph.get_node(*key)?.id, (at.x, at.y))))
                .collect(),
        )
    }

    pub(crate) fn saved_regions(&self) -> Vec<SavedRegion> {
        self.strategy_regions
            .iter()
            .map(|region| SavedRegion {
                contour: region.contour.iter().map(|p| (p.x, p.y)).collect(),
                label: region.label.clone(),
                members: region
                    .members
                    .iter()
                    .filter_map(|key| Some(self.graph.get_node(*key)?.id))
                    .collect(),
            })
            .collect()
    }

    pub(crate) fn saved_mosaic(&self) -> Option<SavedMosaic> {
        if self.mosaic == MosaicState::default() {
            return None;
        }
        let id = |key: &kernel::graph::NodeKey| Some(self.graph.get_node(*key)?.id);
        Some(SavedMosaic {
            group_of: self
                .mosaic
                .group_of
                .iter()
                .filter_map(|(key, group)| Some((id(key)?, group.clone())))
                .collect(),
            group_order: self.mosaic.group_order.clone(),
            member_order: self.mosaic.member_order.iter().filter_map(id).collect(),
            scale: self
                .mosaic
                .scale
                .iter()
                .filter_map(|(key, factor)| Some((id(key)?, *factor)))
                .collect(),
        })
    }

    pub fn apply_cartography_scene_state(&mut self, geometry: &CartographyGeometry) {
        let key_of = |id: &GraphMemberId| self.graph.get_node_key_by_id(*id);
        let seed: Option<Vec<_>> = geometry.seed().map(|seed| {
            seed.iter()
                .filter_map(|(id, (x, y))| Some((key_of(id)?, sceno::Vec2::new(*x, *y))))
                .collect()
        });
        let regions = geometry
            .regions()
            .iter()
            .map(|region| crate::ProjectedRegion {
                contour: region
                    .contour
                    .iter()
                    .map(|(x, y)| PortablePoint::new(*x, *y))
                    .collect(),
                label: region.label.clone(),
                members: region.members.iter().filter_map(&key_of).collect(),
            })
            .collect();
        match seed {
            Some(seed) => self.grammar.seed_book_mut().set(seed),
            None => {
                self.grammar.seed_book_mut().restore_recipe();
            },
        }
        self.strategy_regions = regions;
        self.mosaic = match geometry.mosaic() {
            None => MosaicState::default(),
            Some(saved) => MosaicState {
                group_of: saved
                    .group_of
                    .iter()
                    .filter_map(|(id, group)| Some((key_of(id)?, group.clone())))
                    .collect(),
                group_order: saved.group_order.clone(),
                member_order: saved.member_order.iter().filter_map(&key_of).collect(),
                scale: saved
                    .scale
                    .iter()
                    .filter_map(|(id, factor)| Some((key_of(id)?, *factor)))
                    .collect(),
                ..MosaicState::default()
            },
        };
    }
}
