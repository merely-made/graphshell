use kernel::graph::{GraphInputKey, NodeKey};

use crate::canvas::law_inputs::{
    law_inputs_without_relation_edges, with_meaning, with_occurrence_edges,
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LawKey {
    view: PhysicsViewKey,
    sites: GraphInputKey,
    sources: LawSources,
}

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
    pub(crate) fn controller_topology(&self) -> seiche::EdgeTopology {
        self.folded_topology()
    }

    pub(super) fn unfolded_topology(&self) -> seiche::EdgeTopology {
        match &self.occurrence_edges {
            Some(edges) => edges.iter().copied().collect(),
            None => self.held_links().topology(),
        }
    }

    pub(crate) fn link_edges(&self) -> Vec<(NodeKey, NodeKey)> {
        self.held_links().topology().iter().copied().collect()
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
        self.laws_built_from = self.law_key();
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
            let inputs = inputs.with_edges(self.link_edges());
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

    fn law_key(&self) -> Option<LawKey> {
        let settles_later = [PhysicsKindSource::Cluster, PhysicsKindSource::Meaning]
            .into_iter()
            .any(|source| self.physics_reads(source));
        (!settles_later).then(|| LawKey {
            view: self.physics_view_key(),
            sites: self.graph.url_grouping_input_key(),
            sources: self.law_sources(),
        })
    }

    pub(crate) fn laws_are_current(&self) -> bool {
        self.laws_built_from.is_some() && self.laws_built_from == self.law_key()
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

    pub(super) fn law_inputs_now(&self) -> LawInputs<'_> {
        let inputs = law_inputs_without_relation_edges(&self.graph, None, None);
        let inputs = inputs.with_edges(self.link_edges());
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
}
