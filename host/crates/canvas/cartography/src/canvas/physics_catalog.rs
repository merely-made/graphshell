use std::collections::HashMap;

use kernel::graph::NodeKey;

use crate::canvas::law_inputs::{
    law_inputs_without_relation_edges, with_link_hides, with_meaning, with_occurrence_edges,
    with_registry,
};
use crate::canvas::{Canvas, SETTLE_TICKS};
use crate::signals::physics::PhysicsViewKey;

pub(crate) use seiche::catalog::{LawInputs, LawSources};
#[cfg(test)]
pub(crate) use seiche::catalog::{
    CHARGE_STRENGTH, LAW_SEED, ORBIT_CENTRING, ORBIT_EXCLUSION_REACH, density_law,
};
pub use seiche::catalog::{
    DENSITY_MAX_PASSES, DENSITY_MIN_PASSES, DENSITY_PATIENCE, DENSITY_RESOLUTION, DENSITY_STOP,
};

pub use seiche::{
    DENSITY_ADMITS, DENSITY_REFUSAL, OverlayRefusal, PhysicsDepthSource, PhysicsKindSource,
    PhysicsLaw, PhysicsMassSource, PhysicsOverlay,
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LayoutStats {
    pub energy: f32,
    pub spread: f32,
    pub overlaps: usize,
    pub stretch: f32,
    pub mass_area_rank: f32,
    pub density_cv: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhysicsProfile {
    pub id: &'static str,
    pub label: &'static str,
    pub law: PhysicsLaw,
    pub overlays: &'static [PhysicsOverlay],
}

pub const CANVAS_PHYSICS_LAWS: &[(&str, &str)] = &[
    ("spring.rapier", "Springs"),
    ("charge.barnes-hut", "Charge"),
    ("stress.kamada-kawai", "Stress"),
    ("energy.linlog", "Energy"),
    ("orbit.gravity", "Orbit"),
    ("kinds.particle-life", "Kinds"),
    ("flock.boids", "Flock"),
    ("sync.kuramoto", "Sync"),
    ("flow.magnetic", "Flow"),
    ("anneal.davidson-harel", "Anneal"),
    ("still.default", "Still"),
    ("density.gastner-newman", "Density"),
];

pub const CANVAS_PHYSICS_OVERLAYS: &[(&str, &str)] = &[
    ("degree-repulsion", "Hub room"),
    ("domain-cluster", "Group pull"),
    ("hub-gravity", "Hub pull"),
    ("depth-gravity", "Depth"),
    ("grid-snap", "Grid"),
    ("gravity-locus", "Centre"),
    ("tide", "Tide"),
    ("skeleton", "Skeleton"),
];

pub const CANVAS_PHYSICS_KIND_SOURCES: &[(&str, &str)] = &[
    ("site", "By site"),
    ("cluster", "By cluster"),
    ("coloring", "By colouring"),
    ("component", "By island"),
    ("degree", "By degree"),
    ("meaning", "By meaning"),
];

pub const CANVAS_PHYSICS_MASS_SOURCES: &[(&str, &str)] =
    &[("degree", "By degree"), ("pagerank", "By rank")];

pub const CANVAS_PHYSICS_DEPTH_SOURCES: &[(&str, &str)] = &[
    ("roots", "From roots"),
    ("layers", "By layer"),
    ("focus", "From focus"),
];

pub const CANVAS_PHYSICS_PROFILES: &[PhysicsProfile] = &[
    PhysicsProfile {
        id: "liquid",
        label: "Liquid",
        law: PhysicsLaw::Springs,
        overlays: &[PhysicsOverlay::GravityLocus],
    },
    PhysicsProfile {
        id: "gas",
        label: "Gas",
        law: PhysicsLaw::Charge,
        overlays: &[],
    },
    PhysicsProfile {
        id: "solid",
        label: "Solid",
        law: PhysicsLaw::Springs,
        overlays: &[
            PhysicsOverlay::DomainCluster,
            PhysicsOverlay::DegreeRepulsion,
        ],
    },
    PhysicsProfile {
        id: "archipelago",
        label: "Archipelago",
        law: PhysicsLaw::Energy,
        overlays: &[
            PhysicsOverlay::DomainCluster,
            PhysicsOverlay::DegreeRepulsion,
        ],
    },
    PhysicsProfile {
        id: "constellation",
        label: "Constellation",
        law: PhysicsLaw::Springs,
        overlays: &[PhysicsOverlay::DegreeRepulsion, PhysicsOverlay::HubGravity],
    },
    PhysicsProfile {
        id: "lattice",
        label: "Lattice",
        law: PhysicsLaw::Stress,
        overlays: &[PhysicsOverlay::GridSnap],
    },
    PhysicsProfile {
        id: "tide",
        label: "Tide",
        law: PhysicsLaw::Springs,
        overlays: &[PhysicsOverlay::Tide],
    },
    PhysicsProfile {
        id: "sediment",
        label: "Sediment",
        law: PhysicsLaw::Springs,
        overlays: &[PhysicsOverlay::DepthGravity],
    },
    PhysicsProfile {
        id: "magnet",
        label: "Magnet",
        law: PhysicsLaw::Flow,
        overlays: &[],
    },
    PhysicsProfile {
        id: "void",
        label: "Void",
        law: PhysicsLaw::Still,
        overlays: &[],
    },
    PhysicsProfile {
        id: "law.springs",
        label: "Springs",
        law: PhysicsLaw::Springs,
        overlays: &[],
    },
    PhysicsProfile {
        id: "law.stress",
        label: "Stress",
        law: PhysicsLaw::Stress,
        overlays: &[],
    },
    PhysicsProfile {
        id: "law.energy",
        label: "Energy",
        law: PhysicsLaw::Energy,
        overlays: &[],
    },
    PhysicsProfile {
        id: "law.orbit",
        label: "Orbit",
        law: PhysicsLaw::Orbit,
        overlays: &[],
    },
    PhysicsProfile {
        id: "law.kinds",
        label: "Kinds",
        law: PhysicsLaw::Kinds,
        overlays: &[],
    },
    PhysicsProfile {
        id: "law.flock",
        label: "Flock",
        law: PhysicsLaw::Flock,
        overlays: &[],
    },
    PhysicsProfile {
        id: "law.sync",
        label: "Sync",
        law: PhysicsLaw::Sync,
        overlays: &[],
    },
    PhysicsProfile {
        id: "law.anneal",
        label: "Anneal",
        law: PhysicsLaw::Anneal,
        overlays: &[],
    },
    PhysicsProfile {
        id: "skeleton",
        label: "Skeleton",
        law: PhysicsLaw::Charge,
        overlays: &[PhysicsOverlay::Skeleton],
    },
    PhysicsProfile {
        id: "law.density",
        label: "Density",
        law: PhysicsLaw::Density,
        overlays: &[],
    },
];

pub fn physics_profile(id: &str) -> Option<&'static PhysicsProfile> {
    CANVAS_PHYSICS_PROFILES
        .iter()
        .find(|profile| profile.id == id)
}

impl Canvas {
    pub(crate) fn controller_topology_reading(
        &self,
    ) -> Option<super::seiche_bridge::VisibleRelationTopology> {
        self.occurrence_edges.is_none().then(|| {
            super::seiche_bridge::visible_relation_topology_with_assertion_hides(
                &self.graph,
                &self.hidden_edges,
                &self.hidden_links,
                &self.hidden_assertions,
            )
        })
    }

    pub(crate) fn controller_topology(&self) -> seiche::EdgeTopology {
        self.controller_topology_reading()
            .map(|reading| reading.edge_topology())
            .unwrap_or_else(|| {
                self.occurrence_edges
                    .as_ref()
                    .expect("occurrence topology selected when no relation reading exists")
                    .iter()
                    .copied()
                    .collect()
            })
    }

    pub(crate) fn controller_edges(&self) -> Vec<(NodeKey, NodeKey)> {
        self.controller_topology().iter().copied().collect()
    }
    pub(crate) fn physics_forces_are_graph_bound(&self) -> bool {
        self.physics_composition.is_some()
            || self.physics_law.graph_bound()
            || self.physics_overlays.iter().any(|o| o.graph_bound())
            || (self.physics_mass_source == PhysicsMassSource::PageRank
                && self.physics_overlays.iter().any(|o| o.weighted()))
    }

    pub fn physics_never_rests(&self) -> bool {
        if self.roles.encoded == seiche::Axes::BOTH {
            return false;
        }
        let laws = self.physics_composition.as_ref().map_or_else(
            || vec![self.physics_law],
            crate::canvas::composition::PhysicsComposition::laws,
        );
        laws.iter().any(|law| law.never_rests())
            || self.physics_overlays.iter().any(|o| o.never_rests())
    }

    fn law_sources(&self) -> LawSources {
        LawSources {
            kind: self.physics_kind_source,
            groups: self.physics_group_source,
            mass: self.physics_mass_source,
            depth: self.physics_depth_source,
            focus: self.focused_key(),
            seed: self.dynamics.seed,
        }
    }

    pub(crate) fn rebuild_law_forces(&mut self) {
        #[cfg(test)]
        {
            self.law_rebuilds += 1;
        }
        if self.roles.encoded == seiche::Axes::BOTH {
            let cutoff = 2.0 * seiche::NODE_BODY_RADIUS;
            if self.physics.runs_inline() {
                #[cfg(feature = "physics-engine")]
                self.physics.set_forces(vec![Box::new(seiche::NodeExclusion {
                    cutoff,
                    ..Default::default()
                })]);
            } else {
                self.physics
                    .set_force_set(seiche::ForceSetDescriptor {
                        contact_cutoff: Some(cutoff),
                        ..crate::canvas::seiche_bridge::springs_descriptor()
                    });
            }
            return;
        }
        let wants_clusters = self.physics_reads(PhysicsKindSource::Cluster);
        if wants_clusters {
            self.ensure_community_fresh();
        }
        if self.physics_reads(PhysicsKindSource::Meaning) {
            self.refresh_meaning();
        }
        let sources = self.law_sources();
        self.channels.sites(&self.graph);
        let inline = self.physics.runs_inline();
        {
            let inputs = law_inputs_without_relation_edges(
                &self.graph,
                if wants_clusters {
                    self.channels.community_held()
                } else {
                    None
                },
                self.channels.sites_fresh(&self.graph),
            );
            let inputs = with_link_hides(
                inputs,
                &self.graph,
                &self.hidden_edges,
                &self.hidden_links,
                &self.hidden_assertions,
            );
            let inputs = with_occurrence_edges(inputs, self.occurrence_edges.as_deref());
            let inputs = with_meaning(inputs, self.meaning.snapshot());
            if inline {
                #[cfg(feature = "physics-engine")]
                {
                    let inputs = with_registry(inputs, &self.channels, self.physics_view_key());
                    let forces = self.composed_forces(&inputs, sources);
                    self.physics.set_forces(forces);
                }
            } else {
                let revision = {
                    use std::hash::{Hash, Hasher};
                    let mut hasher = std::collections::hash_map::DefaultHasher::new();
                    self.physics_view_key().hash(&mut hasher);
                    hasher.finish()
                };
                let descriptor = inputs.with_revision(Some(revision)).describe(
                    self.physics_law,
                    self.physics_composition.as_ref(),
                    &self.physics_overlays,
                    sources,
                );
                self.physics.set_force_set(descriptor);
            }
        }
        #[cfg(all(test, feature = "meaning"))]
        if self.physics_reads(PhysicsKindSource::Meaning) {
            self.meaning.built_from = self.meaning.snapshot().map(|s| s.run);
        }
    }

    pub(crate) fn physics_reads(&self, source: PhysicsKindSource) -> bool {
        use super::composition::{GroupSource, PhysicsComposition};
        (self.physics_law == PhysicsLaw::Kinds && self.physics_kind_source == source)
            || (self.physics_group_source == source
                && self
                    .physics_overlays
                    .contains(&PhysicsOverlay::DomainCluster))
            || matches!(
                &self.physics_composition,
                Some(PhysicsComposition::Grouped(grouping))
                    if grouping.groups == GroupSource::Channel(source)
            )
    }

    pub(crate) fn settle_for_law(&mut self) {
        if self.physics_never_rests() {
            self.settle_physics(u32::MAX);
        } else {
            self.settle_physics(SETTLE_TICKS);
        }
    }

    pub fn physics_energy(&self) -> f32 {
        self.physics.kinetic_energy()
    }

    pub fn layout_stats(&self) -> LayoutStats {
        let positions: Vec<(NodeKey, euclid::default::Point2D<f32>)> =
            self.view.positions().collect();
        let n = positions.len();
        if n == 0 {
            return LayoutStats {
                energy: self.physics_energy(),
                ..LayoutStats::default()
            };
        }
        let centroid = positions
            .iter()
            .fold(euclid::default::Vector2D::<f32>::zero(), |acc, (_, p)| {
                acc + p.to_vector()
            })
            / n as f32;
        let spread = (positions
            .iter()
            .map(|(_, p)| (p.to_vector() - centroid).square_length())
            .sum::<f32>()
            / n as f32)
            .sqrt();
        let diameter = 2.0 * crate::canvas::NODE_HALF;
        let mut overlaps = 0;
        for i in 0..n {
            for j in (i + 1)..n {
                if (positions[i].1 - positions[j].1).length() < diameter {
                    overlaps += 1;
                }
            }
        }
        let (mass_area_rank, density_cv) = {
            let masses: HashMap<NodeKey, f32> = self
                .law_inputs_now()
                .masses(self.physics_mass_source)
                .into_iter()
                .collect();
            let points: Vec<(f32, f32)> = positions.iter().map(|(_, p)| (p.x, p.y)).collect();
            let weights: Vec<f32> = positions
                .iter()
                .map(|(k, _)| masses.get(k).copied().unwrap_or(1.0))
                .collect();
            crate::canvas::area_share::mass_area_stats(&points, &weights)
        };
        let at: HashMap<NodeKey, euclid::default::Point2D<f32>> = positions.into_iter().collect();
        let edges = self.controller_edges();
        let lengths: Vec<f32> = edges
            .iter()
            .filter_map(|(a, b)| Some((*at.get(a)? - *at.get(b)?).length()))
            .collect();
        let stretch = if lengths.is_empty() {
            0.0
        } else {
            let mean_edge = lengths.iter().sum::<f32>() / lengths.len() as f32;
            let keys: Vec<NodeKey> = at.keys().copied().collect();
            let mut farthest: Option<(NodeKey, NodeKey, u32)> = None;
            for (a, b, hops) in seiche::graph_distances(keys.iter().copied(), &edges) {
                if farthest.is_none_or(|(_, _, best)| hops > best) {
                    farthest = Some((a, b, hops));
                }
            }
            match farthest {
                Some((a, b, _)) if mean_edge > 0.0 => (at[&a] - at[&b]).length() / mean_edge,
                _ => 0.0,
            }
        };
        LayoutStats {
            energy: self.physics_energy(),
            spread,
            overlaps,
            stretch,
            mass_area_rank,
            density_cv,
        }
    }

    fn law_inputs_now(&self) -> LawInputs<'_> {
        let inputs = law_inputs_without_relation_edges(&self.graph, None, None);
        let inputs = with_link_hides(
            inputs,
            &self.graph,
            &self.hidden_edges,
            &self.hidden_links,
            &self.hidden_assertions,
        );
        let inputs = with_occurrence_edges(inputs, self.occurrence_edges.as_deref());
        with_registry(inputs, &self.channels, self.physics_view_key())
    }

    pub(crate) fn physics_view_key(&self) -> PhysicsViewKey {
        PhysicsViewKey {
            structure: self.graph.structural_input_key(),
            view: self.physics_view_revision,
        }
    }

    #[cfg(test)]
    pub(crate) fn law_force_count(&self) -> usize {
        self.physics.force_count()
    }

    #[cfg(test)]
    pub(crate) fn law_rebuilds(&self) -> usize {
        self.law_rebuilds
    }

    #[cfg(test)]
    pub(crate) fn law_inputs(&self) -> LawInputs<'_> {
        self.law_inputs_now()
    }

    pub fn layout_stats_without_stretch(&self) -> LayoutStats {
        let positions: Vec<euclid::default::Point2D<f32>> =
            self.view.positions().map(|(_, p)| p).collect();
        let n = positions.len();
        if n == 0 {
            return LayoutStats {
                energy: self.physics_energy(),
                ..LayoutStats::default()
            };
        }
        let centroid = positions
            .iter()
            .fold(euclid::default::Vector2D::<f32>::zero(), |acc, p| {
                acc + p.to_vector()
            })
            / n as f32;
        let spread = (positions
            .iter()
            .map(|p| (p.to_vector() - centroid).square_length())
            .sum::<f32>()
            / n as f32)
            .sqrt();
        let diameter = 2.0 * crate::canvas::NODE_HALF;
        let cell_of = |p: &euclid::default::Point2D<f32>| {
            (
                (p.x / diameter).floor() as i64,
                (p.y / diameter).floor() as i64,
            )
        };
        let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (i, p) in positions.iter().enumerate() {
            grid.entry(cell_of(p)).or_default().push(i);
        }
        let mut overlaps = 0;
        for (i, p) in positions.iter().enumerate() {
            let (cx, cy) = cell_of(p);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for &j in grid.get(&(cx + dx, cy + dy)).into_iter().flatten() {
                        if j > i && (positions[j] - *p).length() < diameter {
                            overlaps += 1;
                        }
                    }
                }
            }
        }
        LayoutStats {
            energy: self.physics_energy(),
            spread,
            overlaps,
            stretch: 0.0,
            ..LayoutStats::default()
        }
    }
}
