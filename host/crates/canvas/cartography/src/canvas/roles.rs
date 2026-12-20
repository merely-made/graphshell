use super::actions::{ArrangementAction, PermittedActions};
use super::at_rest::AtRest;
use super::channels::Channel;
use super::law_inputs::{
    law_inputs_without_relation_edges, with_link_hides, with_meaning, with_registry,
};
use super::physics_catalog::PhysicsKindSource;
use super::reader::KeyMove;
use super::*;
use seiche::{Role, RoleTable};

pub const SETTLED_ARRANGEMENT: &str = "settled";

#[derive(Clone, Debug, PartialEq)]
pub struct StopReturn {
    pub(super) source: super::host_results::LayoutResultSource,
    pub from: Vec<(NodeKey, PortablePoint)>,
    pub to: Vec<(NodeKey, PortablePoint)>,
    pub duration_ms: Option<u32>,
}

impl StopReturn {
    pub fn new(
        canvas: &Canvas,
        from: Vec<(NodeKey, PortablePoint)>,
        to: Vec<(NodeKey, PortablePoint)>,
        duration_ms: Option<u32>,
    ) -> Self {
        Self {
            source: super::host_results::LayoutResultSource::capture(canvas),
            from,
            to,
            duration_ms,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ArrangementRoles {
    pub(crate) table: RoleTable,
    group_source: PhysicsKindSource,
    pub(crate) stiffness: f32,
    pub(crate) encoded: seiche::Axes,
    pinned: HashSet<NodeKey>,
    resume_after_pick: bool,
    settled: Option<Vec<(NodeKey, PortablePoint)>>,
    settles: u64,
    stop_return: Option<StopReturn>,
    rest: AtRest,
    pub(crate) actions: PermittedActions,
    pub(crate) key_move: Option<KeyMove>,
    pub(crate) last_key_move: Option<KeyMove>,
}

impl Default for ArrangementRoles {
    fn default() -> Self {
        Self {
            table: RoleTable::default(),
            group_source: PhysicsKindSource::Site,
            stiffness: seiche::DEFAULT_ANCHOR_STIFFNESS,
            encoded: seiche::Axes::NONE,
            pinned: HashSet::new(),
            resume_after_pick: false,
            settled: None,
            settles: 0,
            stop_return: None,
            rest: AtRest::default(),
            actions: PermittedActions::default(),
            key_move: None,
            last_key_move: None,
        }
    }
}

impl ArrangementRoles {
    pub(super) fn retain_members(&mut self, keep: impl Fn(&NodeKey) -> bool) -> bool {
        self.table.items.retain(|key, _| keep(key));
        self.pinned.retain(&keep);
        if let Some(settled) = &mut self.settled {
            settled.retain(|(key, _)| keep(key));
        }
        if let Some(ret) = &mut self.stop_return {
            ret.from.retain(|(key, _)| keep(key));
            ret.to.retain(|(key, _)| keep(key));
        }
        self.rest.retain_members(&keep);
        let cancelled = self.key_move.is_some_and(|move_| !keep(&move_.node));
        if cancelled {
            self.key_move = None;
        }
        if self.last_key_move.is_some_and(|move_| !keep(&move_.node)) {
            self.last_key_move = None;
        }
        cancelled
    }
}

impl Canvas {
    pub fn arrangement_roles(&self) -> &RoleTable {
        &self.roles.table
    }

    pub fn set_arrangement_roles(&mut self, table: RoleTable) {
        self.roles.table = table;
        self.sync_arrangement_roles();
        self.settle_physics(SETTLE_TICKS);
    }

    pub fn set_arrangement_role(&mut self, role: Role) {
        self.roles.table.default = role;
        self.sync_arrangement_roles();
        self.settle_physics(SETTLE_TICKS);
    }

    pub fn set_group_role(&mut self, group: &str, role: Option<Role>) {
        match role {
            Some(role) => self.roles.table.groups.insert(group.to_string(), role),
            None => self.roles.table.groups.remove(group),
        };
        self.sync_arrangement_roles();
        self.settle_physics(SETTLE_TICKS);
    }

    pub fn set_member_role(&mut self, member: uuid::Uuid, role: Option<Role>) -> bool {
        let Some(key) = self.graph.get_node_key_by_id(member) else {
            return false;
        };
        if role == Some(Role::Pinned) && !self.permits(key, ArrangementAction::Pin) {
            return false;
        }
        match role {
            Some(role) => self.roles.table.items.insert(key, role),
            None => self.roles.table.items.remove(&key),
        };
        self.sync_arrangement_roles();
        self.settle_physics(SETTLE_TICKS);
        true
    }

    pub fn role_group_source(&self) -> PhysicsKindSource {
        self.roles.group_source
    }

    pub fn set_role_group_source(&mut self, source: PhysicsKindSource) {
        if self.roles.group_source != source {
            self.roles.group_source = source;
            self.sync_arrangement_roles();
            self.settle_physics(SETTLE_TICKS);
        }
    }

    fn refresh_role_groups(&mut self) {
        match self.roles.group_source {
            PhysicsKindSource::Cluster => self.ensure_community_fresh(),
            PhysicsKindSource::Meaning => {
                self.refresh_meaning();
            },
            _ => {},
        }
    }

    fn role_group_labels(&self) -> Option<HashMap<NodeKey, String>> {
        let source = self.roles.group_source;
        if source == PhysicsKindSource::Site {
            return None;
        }
        let channel = Channel::Groups(source).id();
        let inputs = law_inputs_without_relation_edges(
            &self.graph,
            self.channels.community_held(),
            self.channels.sites_fresh(&self.graph),
        );
        let inputs = with_link_hides(
            inputs,
            &self.graph,
            &self.hidden_edges,
            &self.hidden_links,
            &self.hidden_assertions,
        );
        let inputs = with_meaning(inputs, self.meaning.snapshot());
        let inputs = with_registry(inputs, &self.channels, self.physics_view_key());
        let groups = inputs.groups(source);
        let mut smallest: HashMap<u32, uuid::Uuid> = HashMap::new();
        for (key, group) in &groups {
            if let Some(node) = self.graph.get_node(*key) {
                let id = smallest.entry(*group).or_insert(node.id);
                *id = (*id).min(node.id);
            }
        }
        Some(
            groups
                .into_iter()
                .filter_map(|(key, group)| {
                    Some((key, format!("{channel}#{}", smallest.get(&group)?)))
                })
                .collect(),
        )
    }

    fn role_group_in(
        &self,
        key: NodeKey,
        labels: &Option<HashMap<NodeKey, String>>,
    ) -> Option<String> {
        match labels {
            Some(labels) => labels.get(&key).cloned(),
            None => self
                .graph
                .get_node(key)
                .map(|node| Graph::url_grouping_key(node.url()).to_string()),
        }
    }

    pub fn role_group_of(&self, key: NodeKey) -> Option<String> {
        self.role_group_in(key, &self.role_group_labels())
    }

    fn role_in(&self, key: NodeKey, labels: &Option<HashMap<NodeKey, String>>) -> Role {
        if self.pinned_nodes.contains(&key) {
            return Role::Pinned;
        }
        self.roles
            .table
            .role(key, self.role_group_in(key, labels).as_deref())
    }

    fn roles_of(&self, keys: impl IntoIterator<Item = NodeKey>) -> HashMap<NodeKey, Role> {
        let labels = self.role_group_labels();
        keys.into_iter()
            .map(|key| (key, self.role_in(key, &labels)))
            .collect()
    }

    pub fn member_role(&self, member: uuid::Uuid) -> Option<Role> {
        let key = self.graph.get_node_key_by_id(member)?;
        self.roles.table.items.get(&key).copied()
    }

    pub fn arrangement_role_of(&self, key: NodeKey) -> Role {
        self.role_in(key, &self.role_group_labels())
    }

    pub fn anchor_stiffness(&self) -> f32 {
        self.roles.stiffness
    }

    pub fn set_anchor_stiffness(&mut self, stiffness: f32) {
        self.roles.stiffness = stiffness.max(0.0);
        self.sync_arrangement_roles();
        self.settle_physics(SETTLE_TICKS);
    }

    pub(crate) fn arrangement_slot(&self, key: NodeKey) -> Option<PortablePoint> {
        self.strategy_positions
            .as_ref()?
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, p)| *p)
    }

    pub(crate) fn arrangement_pin_installed(&self, key: NodeKey) -> bool {
        self.roles.pinned.contains(&key)
    }

    pub(crate) fn arrangement_axis_locks(&self) -> seiche::Axes {
        if self.roles.encoded == seiche::Axes::BOTH {
            seiche::Axes::NONE
        } else {
            self.roles.encoded
        }
    }

    pub(crate) fn sync_arrangement_roles(&mut self) {
        self.refresh_role_groups();
        let playing = !self.physics_paused;
        let mut pinned = HashSet::new();
        let mut anchors = Vec::new();
        let dragged = self.drag.map(|d| d.node);
        if let Some(slots) = self.strategy_positions.clone() {
            let roles = self.roles_of(slots.iter().map(|(key, _)| *key));
            for (key, at) in slots {
                if self.pinned_nodes.contains(&key) {
                    continue;
                }
                let role = roles[&key];
                if dragged == Some(key) {
                    if role == Role::Pinned {
                        pinned.insert(key);
                    }
                    continue;
                }
                match role {
                    Role::Seeded => {},
                    Role::Anchored => anchors.push((key, (at.x, at.y))),
                    Role::Pinned => {
                        self.physics.pin(key, at);
                        pinned.insert(key);
                    },
                }
            }
        }
        for key in self.roles.pinned.difference(&pinned) {
            if !self.pinned_nodes.contains(key) {
                self.physics.unpin(*key);
            }
        }
        self.roles.pinned = pinned;
        let held = self.arrangement_axis_locks();
        self.physics
            .set_axis_locks(self.view.positions().map(|(key, _)| (key, held)).collect());
        let force = (playing && !anchors.is_empty())
            .then(|| seiche::AnchorSpring::new(anchors).with_stiffness(self.roles.stiffness));
        self.physics.set_anchor_force(force);
    }
}

#[path = "roles/motion.rs"]
mod motion;
