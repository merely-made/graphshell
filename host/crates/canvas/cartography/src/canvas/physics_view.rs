use super::Canvas;
use super::dynamics_spec::{
    BindError, Bound, BoundRoot, BoundSources, DynamicsSpec, Node, bind, bind_shape,
};
use super::physics_catalog::{
    CANVAS_PHYSICS_PROFILES, OverlayRefusal, PhysicsDepthSource, PhysicsKindSource, PhysicsLaw,
    PhysicsMassSource, PhysicsOverlay, physics_profile,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhysicsChoice {
    pub law: PhysicsLaw,
    pub overlays: Vec<PhysicsOverlay>,
    pub kind: PhysicsKindSource,
    pub groups: PhysicsKindSource,
    pub mass: PhysicsMassSource,
    pub depth: PhysicsDepthSource,
}

impl Default for PhysicsChoice {
    fn default() -> Self {
        Self {
            law: PhysicsLaw::Springs,
            overlays: Vec::new(),
            kind: PhysicsKindSource::Site,
            groups: PhysicsKindSource::Site,
            mass: PhysicsMassSource::Degree,
            depth: PhysicsDepthSource::Roots,
        }
    }
}

impl PhysicsChoice {
    pub fn into_spec(&self) -> DynamicsSpec {
        let mut spec = DynamicsSpec::new(self.law_node());
        spec.channels = self.sources().channels();
        spec
    }

    pub fn write_into(&self, spec: &mut DynamicsSpec, running: &PhysicsChoice) {
        spec.channels = self.sources().channels();
        if self.law != running.law || self.overlays != running.overlays {
            spec.root = self.law_node();
        }
    }

    fn law_node(&self) -> Node {
        let mut root = Node::preset(self.law.id());
        root.overlays_mut()
            .extend(self.overlays.iter().map(|o| Node::preset(o.id())));
        root
    }

    pub fn from_spec(spec: &DynamicsSpec) -> Result<Self, BindError> {
        Ok(Self::flat(bind(spec)?))
    }

    pub fn view(spec: &DynamicsSpec) -> Result<Self, BindError> {
        Ok(Self::flat(bind_shape(spec)?))
    }

    pub fn live(canvas: &Canvas) -> Self {
        Self {
            law: canvas.physics_law,
            overlays: canvas.physics_overlays.clone(),
            kind: canvas.physics_kind_source,
            groups: canvas.physics_group_source,
            mass: canvas.physics_mass_source,
            depth: canvas.physics_depth_source,
        }
    }

    pub(crate) fn flat(bound: Bound) -> Self {
        let (law, overlays) = match bound.root {
            BoundRoot::Law { law, overlays } | BoundRoot::Composed { law, overlays, .. } => {
                (law, overlays)
            },
            BoundRoot::Schedule(stages) => (stages[0].law, stages[0].overlays.clone()),
        };
        Self::of(law, overlays, bound.sources)
    }

    fn of(law: PhysicsLaw, overlays: Vec<PhysicsOverlay>, sources: BoundSources) -> Self {
        Self {
            law,
            overlays,
            kind: sources.kind,
            groups: sources.groups,
            mass: sources.mass,
            depth: sources.depth,
        }
    }

    pub fn sources(&self) -> BoundSources {
        BoundSources {
            kind: self.kind,
            groups: self.groups,
            mass: self.mass,
            depth: self.depth,
        }
    }

    pub fn admitted(mut self) -> (Self, Option<OverlayRefusal>) {
        let mut seen = Vec::new();
        self.overlays.retain(|o| {
            let first = !seen.contains(o);
            seen.push(*o);
            first
        });
        let law = self.law;
        let (refused, kept): (Vec<_>, Vec<_>) = self
            .overlays
            .iter()
            .partition(|o| law.refuses(**o).is_some());
        self.overlays = kept;
        let refusal = refused.first().map(|first| OverlayRefusal {
            law,
            reason: law.refuses(*first).unwrap_or_default(),
            refused: refused.clone(),
        });
        (self, refusal)
    }

    pub fn with_profile(self, id: &str) -> Option<Self> {
        let profile = physics_profile(id)?;
        Some(Self {
            law: profile.law,
            overlays: profile.overlays.to_vec(),
            ..self
        })
    }

    pub fn profile_id(&self) -> Option<&'static str> {
        CANVAS_PHYSICS_PROFILES
            .iter()
            .find(|profile| profile.law == self.law && profile.overlays == self.overlays.as_slice())
            .map(|profile| profile.id)
    }
}
