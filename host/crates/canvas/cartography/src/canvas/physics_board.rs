use std::collections::{HashMap, HashSet};

use euclid::default::Point2D;
use kernel::graph::NodeKey;
#[cfg(feature = "physics-engine")]
use seiche::Simulation;
use seiche::{AnchorSpring, Axes, DEFAULT_ANCHOR_STIFFNESS, LayoutView, Physics, Role, RoleTable};

use crate::canvas::SETTLE_TICKS;
use crate::canvas::actions::{self, AdvertisedAction, ArrangementAction, PermittedActions};
use crate::canvas::at_rest::AtRest;
use crate::canvas::composition::PhysicsComposition;
use crate::canvas::dynamics_spec::{BindError, BoundRoot, DynamicsSpec, bind};
use crate::canvas::physics_catalog::{LawInputs, LawSources};
use crate::canvas::physics_view::PhysicsChoice;

pub const DEFAULT_BOARD_ANCHOR_STIFFNESS: f32 = DEFAULT_ANCHOR_STIFFNESS / 24.0;

const SCHEDULE_ON_A_BOARD: &str =
    "a board runs a law or a composition; the canvas drives a schedule's stages";

#[derive(Clone, Debug, PartialEq)]
pub struct BoardItem {
    pub id: String,
    pub slot: (f32, f32),
    pub site: String,
}

pub struct PhysicsBoard {
    physics: Physics,
    synchronous_positions: bool,
    view: LayoutView,
    keys: HashMap<String, NodeKey>,
    next_key: usize,
    items: Vec<BoardItem>,
    links: Vec<(String, String)>,
    stage: DynamicsSpec,
    choice: PhysicsChoice,
    composition: Option<PhysicsComposition>,
    seed: u64,
    roles: RoleTable,
    anchor_stiffness: f32,
    encoded: Axes,
    dragging: Option<NodeKey>,
    rest: AtRest,
    halted: bool,
    actions: PermittedActions,
    key_move: Option<((f32, f32), (f32, f32))>,
    #[cfg(feature = "gpu")]
    physics_device: Option<crate::canvas::PhysicsDevice>,
}

impl Default for PhysicsBoard {
    fn default() -> Self {
        Self::new()
    }
}

impl PhysicsBoard {
    pub fn new() -> Self {
        #[cfg(feature = "physics-engine")]
        let physics = Physics::inline(Simulation::new(), 0);
        #[cfg(not(feature = "physics-engine"))]
        let physics = Physics::remote(Box::new(
            crate::canvas::seiche_bridge::UnavailableTransport::default(),
        ));
        Self::over(physics, cfg!(feature = "physics-engine"))
    }

    pub fn with_transport(transport: Box<dyn seiche::Transport>) -> Self {
        Self::over(Physics::remote(transport), false)
    }

    fn over(physics: Physics, synchronous_positions: bool) -> Self {
        Self {
            physics,
            synchronous_positions,
            view: LayoutView::new(),
            keys: HashMap::new(),
            next_key: 0,
            items: Vec::new(),
            links: Vec::new(),
            stage: PhysicsChoice::default().into_spec(),
            choice: PhysicsChoice::default(),
            composition: None,
            seed: crate::canvas::dynamics_spec::DEFAULT_SEED,
            roles: RoleTable::default(),
            anchor_stiffness: DEFAULT_BOARD_ANCHOR_STIFFNESS,
            encoded: Axes::NONE,
            dragging: None,
            rest: AtRest::default(),
            halted: false,
            actions: PermittedActions::default(),
            key_move: None,
            #[cfg(feature = "gpu")]
            physics_device: None,
        }
    }

    pub fn set_speed(&mut self, speed: seiche::Speed) {
        self.physics.set_speed(speed);
    }

    pub fn set_step_budget(&mut self, budget: Option<seiche::StepBudget>) {
        self.physics.set_step_budget(budget);
    }

    pub fn pace(&self) -> seiche::PaceStats {
        self.physics.pace()
    }

    pub fn offload(&mut self, wake: armillary::Wake) {
        #[cfg(feature = "physics-engine")]
        {
            self.synchronous_positions = false;
            self.physics.offload(wake);
        }
        #[cfg(not(feature = "physics-engine"))]
        let _ = wake;
    }

    pub fn has_synchronous_positions(&self) -> bool {
        self.synchronous_positions
    }

    #[cfg(feature = "gpu")]
    pub fn set_physics_device(&mut self, device: Option<crate::canvas::PhysicsDevice>) {
        crate::canvas::physics_device::install(&mut self.physics, device.as_ref());
        self.physics_device = device;
    }

    #[cfg(feature = "gpu")]
    pub fn repulsion_stats(&self) -> Option<seiche::LaggedStats> {
        self.physics.repulsion_stats()
    }

    pub fn stage(&self) -> &DynamicsSpec {
        &self.stage
    }

    pub fn roles(&self) -> &RoleTable {
        &self.roles
    }

    pub fn set_roles(&mut self, roles: RoleTable) {
        self.roles = roles;
        self.sync_roles();
        self.settle_for_choice();
        self.end_withdrawn_drag();
    }

    pub fn set_item_role(&mut self, id: &str, role: Option<Role>) -> bool {
        let Some(&key) = self.keys.get(id) else {
            return false;
        };
        if role == Some(Role::Pinned) && !self.permits(id, ArrangementAction::Pin) {
            return false;
        }
        match role {
            Some(role) => self.roles.items.insert(key, role),
            None => self.roles.items.remove(&key),
        };
        self.sync_roles();
        self.settle_for_choice();
        self.end_withdrawn_drag();
        true
    }

    pub fn advertised_actions(&self, id: &str) -> Vec<AdvertisedAction> {
        let Some(role) = self.role_of(id) else {
            return Vec::new();
        };
        let mut advertised = Vec::new();
        if self.actions.allows(ArrangementAction::Drag) && role != Role::Pinned {
            advertised
                .push(ArrangementAction::Drag.advertise(actions::board_drag(role, self.encoded)));
        }
        if self.actions.allows(ArrangementAction::Pin) {
            advertised.push(ArrangementAction::Pin.advertise(actions::BOARD_PIN));
        }
        advertised
    }

    pub fn permits(&self, id: &str, action: ArrangementAction) -> bool {
        action.advertised_in(&self.advertised_actions(id))
    }

    pub fn permitted_actions(&self) -> &PermittedActions {
        &self.actions
    }

    pub fn set_permitted_actions(&mut self, permitted: PermittedActions) {
        self.actions = permitted;
        self.end_withdrawn_drag();
    }

    fn end_withdrawn_drag(&mut self) {
        let Some(key) = self.dragging else {
            return;
        };
        let held = self
            .items
            .iter()
            .find(|item| self.keys.get(&item.id) == Some(&key))
            .map(|item| item.id.clone());
        if held.is_some_and(|id| !self.permits(&id, ArrangementAction::Drag)) {
            self.drag_end();
        }
    }

    pub fn role_of(&self, id: &str) -> Option<Role> {
        let key = self.keys.get(id)?;
        let item = self.items.iter().find(|item| item.id == id)?;
        Some(self.roles.role(*key, Some(&item.site)))
    }

    pub fn anchor_stiffness(&self) -> f32 {
        self.anchor_stiffness
    }

    pub fn set_anchor_stiffness(&mut self, stiffness: f32) {
        self.anchor_stiffness = stiffness.max(0.0);
        self.sync_roles();
        self.settle_for_choice();
    }

    pub fn encoded_axes(&self) -> Axes {
        self.encoded
    }

    pub fn encoded_drift(&self) -> f32 {
        self.items
            .iter()
            .filter(|item| self.dragging != Some(self.keys[&item.id]))
            .filter_map(|item| {
                let at = self.view.position_of(self.keys[&item.id])?;
                let x = if self.encoded.x {
                    (at.x - item.slot.0).abs()
                } else {
                    0.0
                };
                let y = if self.encoded.y {
                    (at.y - item.slot.1).abs()
                } else {
                    0.0
                };
                Some(x.max(y))
            })
            .fold(0.0, f32::max)
    }

    pub fn set_encoded_axes(&mut self, axes: Axes) {
        self.encoded = axes;
        self.sync_roles();
        self.rebuild_forces();
        self.settle_for_choice();
    }

    pub fn set_stage(&mut self, stage: &DynamicsSpec) -> Result<(), BindError> {
        if *stage == self.stage {
            return Ok(());
        }
        let bound = bind(stage)?;
        let composition = match &bound.root {
            BoundRoot::Law { .. } => None,
            BoundRoot::Composed { composition, .. } => Some(composition.clone()),
            BoundRoot::Schedule(_) => {
                return Err(BindError::Unbound {
                    place: "root".into(),
                    reason: SCHEDULE_ON_A_BOARD.into(),
                });
            },
        };
        self.seed = bound.seed;
        self.choice = PhysicsChoice::flat(bound);
        self.composition = composition;
        self.stage = stage.clone();
        self.rebuild_forces();
        self.settle_for_choice();
        Ok(())
    }

    fn held_axes(&self) -> Axes {
        if self.encoded == Axes::BOTH {
            Axes::NONE
        } else {
            self.encoded
        }
    }

    fn sync_roles(&mut self) {
        let mut anchors = Vec::new();
        let mut locks = Vec::new();
        let held = self.held_axes();
        for item in &self.items {
            let key = self.keys[&item.id];
            if self.dragging == Some(key) {
                continue;
            }
            match self.roles.role(key, Some(&item.site)) {
                Role::Seeded => self.physics.unpin(key),
                Role::Anchored => {
                    self.physics.unpin(key);
                    anchors.push((key, item.slot));
                },
                Role::Pinned => self
                    .physics
                    .pin(key, Point2D::new(item.slot.0, item.slot.1)),
            }
            locks.push((key, held));
        }
        self.physics.set_axis_locks(locks);
        let force = (self.anchor_stiffness > 0.0 && !anchors.is_empty())
            .then(|| AnchorSpring::new(anchors).with_stiffness(self.anchor_stiffness));
        self.physics.set_anchor_force(force);
    }

    fn rebuild_forces(&mut self) {
        let nodes: Vec<NodeKey> = self.items.iter().map(|item| self.keys[&item.id]).collect();
        let sites: HashMap<NodeKey, String> = self
            .items
            .iter()
            .map(|item| (self.keys[&item.id], item.site.clone()))
            .collect();
        if self.encoded == Axes::BOTH {
            let cutoff = 2.0 * seiche::NODE_BODY_RADIUS;
            if self.physics.runs_inline() {
                #[cfg(feature = "physics-engine")]
                self.physics
                    .set_forces(vec![Box::new(seiche::NodeExclusion {
                        cutoff,
                        ..Default::default()
                    })]);
            } else {
                self.physics.set_force_set(seiche::ForceSetDescriptor {
                    contact_cutoff: Some(cutoff),
                    ..crate::canvas::seiche_bridge::springs_descriptor()
                });
            }
            return;
        }
        let inputs = LawInputs::from_parts(nodes, self.edges(), sites);
        let sources = LawSources {
            kind: self.choice.kind,
            groups: self.choice.groups,
            mass: self.choice.mass,
            depth: self.choice.depth,
            focus: None,
            seed: self.seed,
        };
        self.physics.set_force_set(inputs.describe(
            self.choice.law,
            self.composition.as_ref(),
            &self.choice.overlays,
            sources,
        ));
    }

    fn settle_for_choice(&mut self) {
        self.unpark();
        self.halted = false;
        let laws = self
            .composition
            .as_ref()
            .map_or_else(|| vec![self.choice.law], PhysicsComposition::laws);
        let living = laws.iter().any(|law| law.never_rests())
            || self.choice.overlays.iter().any(|o| o.never_rests());
        self.physics
            .settle(if living { u32::MAX } else { SETTLE_TICKS });
    }
}

#[cfg(test)]
#[path = "physics_board/tests.rs"]
mod tests;

#[path = "physics_board/runtime.rs"]
mod runtime;
