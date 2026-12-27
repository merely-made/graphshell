//! Host policy and string handles for cards. Motion, grabs, roles and rest belong to
//! sceneshifter. Local card lists are projected to a sparse scene; a mounted scene binds
//! its own tables directly, including nested spaces, honoured holds and summary bodies.

use std::collections::HashMap;

use scenery::view::ChangeSet;
use sceneshifter::{BodyId, BodySource, Keys, Roles, Shifter};
use sceno::{InstanceId, Scene, Vec2};
use scenotime::{Revision, SceneEpoch, SceneSnapshot, SceneTables};
use seiche::{Axes, Physics, Role, RoleTable};

use super::actions::{AdvertisedAction, ArrangementAction, PermittedActions};
use super::dynamics_spec::{BindError, DynamicsSpec};
use super::physics_view::PhysicsChoice;
use super::scene_motion::{scene_actions, scene_forces};

#[derive(Clone, Debug, PartialEq)]
pub struct BoardItem {
    pub id: String,
    pub slot: (f32, f32),
    pub site: String,
}

#[derive(Default)]
struct Sites(HashMap<BodyId, String>);

impl BodySource for Sites {
    fn group(&self, id: BodyId) -> Option<String> {
        self.0.get(&id).cloned()
    }
}

pub struct CardMotion {
    pub(super) cards: std::cell::RefCell<super::card_view::CardView>,
    shifter: Shifter,
    names: HashMap<String, BodyId>,
    local: Option<SceneTables>,
    links: Vec<(String, String)>,
    stage: DynamicsSpec,
    actions: PermittedActions,
    key_move: Option<String>,
    #[cfg(feature = "gpu")]
    device: Option<super::PhysicsDevice>,
}

impl Default for CardMotion {
    fn default() -> Self {
        Self::new()
    }
}

impl CardMotion {
    pub fn new() -> Self {
        #[cfg(feature = "physics-engine")]
        let physics = Physics::inline(seiche::Simulation::new(), 0);
        #[cfg(not(feature = "physics-engine"))]
        let physics = Physics::remote(Box::new(
            super::seiche_bridge::UnavailableTransport::default(),
        ));
        Self::over(physics)
    }

    pub fn with_transport(transport: Box<dyn seiche::Transport>) -> Self {
        Self::over(Physics::remote(transport))
    }

    fn over(physics: Physics) -> Self {
        let stage = PhysicsChoice::default().into_spec();
        let mut shifter = Shifter::new(physics, Keys::Assigned, Default::default());
        shifter.set_forces(Some(scene_forces(&stage).expect("default card law")));
        Self {
            cards: Default::default(),
            shifter,
            names: HashMap::new(),
            local: None,
            links: Vec::new(),
            stage,
            actions: PermittedActions::default(),
            key_move: None,
            #[cfg(feature = "gpu")]
            device: None,
        }
    }

    pub fn shifter(&self) -> &Shifter {
        &self.shifter
    }

    pub fn body(&self, name: &str) -> Option<BodyId> {
        self.names.get(name).copied()
    }

    pub fn set_speed(&mut self, speed: seiche::Speed) {
        self.shifter.physics_mut().set_speed(speed);
    }

    pub fn set_step_budget(&mut self, budget: Option<seiche::StepBudget>) {
        self.shifter.physics_mut().set_step_budget(budget);
    }

    pub fn pace(&self) -> seiche::PaceStats {
        self.shifter.physics().pace()
    }

    pub fn offload(&mut self, wake: armillary::Wake) {
        #[cfg(feature = "physics-engine")]
        self.shifter.physics_mut().offload(wake);
        #[cfg(not(feature = "physics-engine"))]
        let _ = wake;
    }

    pub fn has_synchronous_positions(&self) -> bool {
        self.shifter.physics().runs_inline()
    }

    #[cfg(feature = "gpu")]
    pub fn set_physics_device(&mut self, device: Option<super::PhysicsDevice>) {
        super::physics_device::install(self.shifter.physics_mut(), device.as_ref());
        self.device = device;
    }

    #[cfg(feature = "gpu")]
    pub fn repulsion_stats(&self) -> Option<seiche::LaggedStats> {
        self.shifter.physics().repulsion_stats()
    }

    pub fn stage(&self) -> &DynamicsSpec {
        &self.stage
    }

    pub fn set_stage(&mut self, stage: &DynamicsSpec) -> Result<(), BindError> {
        if *stage != self.stage {
            self.shifter.set_forces(Some(scene_forces(stage)?));
            self.stage = stage.clone();
            self.shifter.resume();
        }
        Ok(())
    }

    pub fn set_roles(&mut self, roles: RoleTable) {
        let items = roles
            .items
            .into_iter()
            .filter_map(|(key, role)| match self.shifter.bodies().of_key(key)? {
                BodyId::Item(id) => Some((id, role)),
                BodyId::Fold(_) => None,
            })
            .collect();
        self.shifter.set_roles(Roles {
            default: roles.default,
            groups: roles.groups,
            items,
        });
        self.end_withdrawn_drag();
    }

    pub fn set_item_role(&mut self, id: &str, role: Option<Role>) -> bool {
        let Some(BodyId::Item(instance)) = self.body(id) else {
            return false;
        };
        if role == Some(Role::Pinned) && !self.permits(id, ArrangementAction::Pin) {
            return false;
        }
        let mut roles = self.shifter.roles().clone();
        if let Some(role) = role {
            roles.items.insert(instance, role);
        } else {
            roles.items.remove(&instance);
        }
        self.shifter.set_roles(roles);
        self.end_withdrawn_drag();
        true
    }

    pub fn role_of(&self, id: &str) -> Option<Role> {
        self.shifter.role(self.body(id)?)
    }

    pub fn advertised_actions(&self, id: &str) -> Vec<AdvertisedAction> {
        let Some(role) = self.role_of(id) else {
            return Vec::new();
        };
        let mut list = scene_actions(role, self.encoded_axes(), &self.actions);
        if matches!(self.body(id), Some(BodyId::Fold(_))) {
            list.retain(|action| {
                !ArrangementAction::Pin.advertised_in(std::slice::from_ref(action))
            });
        }
        list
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
        let Some(grab) = self.shifter.grabbed() else {
            self.key_move = None;
            return;
        };
        if !self
            .names
            .iter()
            .any(|(id, body)| *body == grab.body && self.permits(id, ArrangementAction::Drag))
        {
            self.drag_end();
        }
    }

    pub fn anchor_stiffness(&self) -> f32 {
        self.shifter.settings().anchor_stiffness
    }

    pub fn set_anchor_stiffness(&mut self, stiffness: f32) {
        let mut settings = *self.shifter.settings();
        settings.anchor_stiffness = stiffness.max(0.0);
        self.shifter.set_settings(settings);
    }

    pub fn encoded_axes(&self) -> Axes {
        self.shifter.encoded_axes()
    }

    pub fn set_encoded_axes(&mut self, axes: Axes) {
        self.shifter.set_encoded_axes(axes);
    }

    pub fn encoded_drift(&self) -> f32 {
        let axes = self.encoded_axes();
        self.shifter
            .bodies()
            .iter()
            .filter_map(|(id, body)| {
                let at = self.shifter.body_position(id)?;
                let x = if axes.x {
                    (at.x - body.home.x).abs()
                } else {
                    0.0
                };
                let y = if axes.y {
                    (at.y - body.home.y).abs()
                } else {
                    0.0
                };
                Some(x.max(y))
            })
            .fold(0.0, f32::max)
    }

    /// A change of owner starts a binding even when two owners use the same epoch.
    pub fn mount(&mut self, epoch: SceneEpoch, tables: &SceneTables, new_owner: bool) {
        self.local = None;
        self.names.clear();
        self.links.clear();
        let sites = sites(tables);
        if new_owner || self.shifter.epoch() != epoch {
            self.cards = Default::default();
            self.shifter.cancel_grab();
            self.key_move = None;
            let mut roles = self.shifter.roles().clone();
            roles.items.clear();
            self.shifter.set_roles(roles);
            self.shifter.bind(epoch, tables, &sites);
        } else {
            self.cards.get_mut().invalidate();
            self.shifter.patch(
                tables,
                &ChangeSet {
                    structure: true,
                    ..Default::default()
                },
                &sites,
            );
        }
        for (body, _) in self.shifter.bodies().iter() {
            let name = match body {
                BodyId::Item(id) => id.0.to_string(),
                BodyId::Fold(id) => format!("fold:{}", id.0),
            };
            self.names.insert(name, body);
        }
        self.end_withdrawn_drag();
        self.shifter.resume();
    }

    /// String handles are local to this list. Keep sparse slots so a late event cannot
    /// reach a different item after a removal, even if the string comes back.
    pub fn sync(&mut self, items: Vec<BoardItem>) -> usize {
        let reset = self.local.is_none();
        let mut tables = self.local.take().unwrap_or_else(|| {
            self.names.clear();
            SceneSnapshot::from_dense(SceneEpoch(0), Revision(0), Scene::new())
                .expect("empty card scene")
                .tables
        });
        let mut old = std::mem::take(&mut self.names);
        let mut fresh = 0;
        for (index, card) in items.into_iter().enumerate() {
            let id = match old.remove(&card.id) {
                Some(BodyId::Item(id)) => id,
                _ => {
                    fresh += 1;
                    let id = InstanceId(tables.items.len() as u32);
                    tables.items.push(None);
                    tables.item_order.push(None);
                    tables.sources.push(None);
                    id
                },
            };
            let slot = id.0 as usize;
            tables.sources[slot] = Some(sceno::SourceRef::new(card.site, card.id.clone()));
            tables.item_order[slot] = Some(index as i32);
            tables.items[slot] = Some(sceno::ProjectedItem {
                source: sceno::SourceIx(id.0),
                space: Scene::WORLD,
                transform: sceno::Transform2::translation(card.slot.0, card.slot.1),
                footprint: sceno::Footprint::Point,
                representation: sceno::Representation::Card,
                layer: 0,
                visible: true,
                hit: None,
                channels: vec![],
            });
            self.names.insert(card.id, BodyId::Item(id));
        }
        let mut roles = self.shifter.roles().clone();
        if reset {
            roles.items.clear();
        }
        for body in old.values() {
            if let BodyId::Item(id) = body {
                let slot = id.0 as usize;
                tables.items[slot] = None;
                tables.item_order[slot] = None;
                tables.sources[slot] = None;
                roles.items.remove(id);
            }
        }
        if &roles != self.shifter.roles() {
            self.shifter.set_roles(roles);
        }
        self.local = Some(tables);
        self.refresh_cards(reset);
        fresh
    }

    pub fn set_links(&mut self, links: Vec<(String, String)>) {
        if self.links != links {
            self.links = links;
            self.refresh_cards(false);
        }
    }

    fn refresh_cards(&mut self, reset: bool) {
        let Some(tables) = &mut self.local else {
            return;
        };
        let item = |id: &str| match self.names.get(id)? {
            BodyId::Item(id) => Some(*id),
            _ => None,
        };
        tables.relations = self
            .links
            .iter()
            .filter_map(|(a, b)| {
                Some(Some(sceno::RoutedRelation {
                    from: item(a)?,
                    to: item(b)?,
                    space: Scene::WORLD,
                    form: Default::default(),
                    points: vec![],
                    kind: None,
                    weight: None,
                    link_key: None,
                    marks: Default::default(),
                    strength: None,
                }))
            })
            .collect();
        let sites = sites(tables);
        if reset {
            self.shifter.bind(SceneEpoch(0), tables, &sites);
        } else {
            self.cards.get_mut().invalidate();
            self.shifter.patch(
                tables,
                &ChangeSet {
                    structure: true,
                    ..Default::default()
                },
                &sites,
            );
        }
        self.shifter.resume();
        self.end_withdrawn_drag();
    }

    pub fn tick(&mut self) -> bool {
        self.shifter.advance()
    }
    pub fn anchored_home_count(&self) -> usize {
        self.shifter.parked_count()
    }
    pub fn drag_start(&mut self, id: &str) -> bool {
        self.permits(id, ArrangementAction::Drag)
            && self.body(id).is_some_and(|body| self.shifter.grab(body))
    }
    pub fn drag_move(&mut self, x: f32, y: f32) -> bool {
        self.shifter.carry(Vec2::new(x, y))
    }
    pub fn cancel_drag(&mut self) -> bool {
        self.key_move = None;
        self.shifter.cancel_grab().is_some()
    }
    pub fn drag_end(&mut self) -> bool {
        self.key_move = None;
        self.shifter.drop_grabbed().is_some()
    }
    pub fn begin_key_move(&mut self, id: &str) -> bool {
        if !self.drag_start(id) {
            return false;
        }
        self.key_move = Some(id.into());
        true
    }
    pub fn key_moving(&self) -> Option<&str> {
        self.key_move.as_deref()
    }
    pub fn key_move_by(&mut self, dx: f32, dy: f32) -> bool {
        self.key_move.is_some() && self.shifter.carry_by(Vec2::new(dx, dy))
    }
    pub fn end_key_move(&mut self, drop: bool) -> bool {
        if self.key_move.take().is_none() {
            return false;
        }
        if drop {
            self.drag_end()
        } else {
            self.shifter.cancel_grab().is_some()
        }
    }
    pub fn restore(&mut self) {
        self.key_move = None;
        self.shifter.restore();
    }
    pub fn halt(&mut self) {
        self.key_move = None;
        self.shifter.pause();
        self.shifter.cancel_grab();
    }
    pub fn is_settling(&self) -> bool {
        self.shifter.is_settling()
    }
    pub fn position(&self, id: &str) -> Option<(f32, f32)> {
        let at = self.shifter.body_position(self.body(id)?)?;
        Some((at.x, at.y))
    }
    pub fn energy(&self) -> f32 {
        self.shifter.physics().kinetic_energy()
    }
    pub fn gap(&self, a: &str, b: &str) -> Option<f32> {
        let (x, y) = self.position(a)?;
        let (u, v) = self.position(b)?;
        Some(((x - u).powi(2) + (y - v).powi(2)).sqrt())
    }
    pub fn len(&self) -> usize {
        self.names.len()
    }
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

fn sites(tables: &SceneTables) -> Sites {
    Sites(
        tables
            .items
            .iter()
            .enumerate()
            .filter_map(|(i, item)| {
                let source = tables
                    .sources
                    .get(item.as_ref()?.source.0 as usize)?
                    .as_ref()?;
                Some((BodyId::Item(InstanceId(i as u32)), source.adapter.clone()))
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests;
