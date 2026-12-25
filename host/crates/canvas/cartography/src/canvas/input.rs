use euclid::default::{Box2D, Point2D};
use kernel::geometry::PortablePoint;
use kernel::graph::apply::{self as graph_apply, GraphDelta, GraphDeltaResult, apply_graph_delta};
use kernel::graph::{
    Coupling, CouplingId, CouplingResponse, Falloff, Field, FieldDefinition, FieldExtent, FieldId,
    NodeKey, NodeSelector, ScalarField,
};

use super::actions::ArrangementAction;
use super::build::hyperlink;
use super::edge_cells::{
    LinkAppearanceSegment, link_hit_test_segments_mapped, links_in_rect_segments_mapped,
};
use super::node_billboard::Projector;
use super::seiche_bridge::seed_cluster;
use super::{
    CLICK_SLOP, Canvas, ContextRequest, Drag, EDGE_PICK_TOL, EmptyPress, ORBIT_TILT_PER_PX,
    ORBIT_YAW_PER_PX, PointerButton, SETTLE_TICKS, WHEEL_PAN_SCALE, ZOOM_STEP,
};
use seiche::Role;

const DEFAULT_FIELD_RADIUS: f32 = 120.0;

const DEFAULT_FIELD_STRENGTH: f32 = 5000.0;

impl Canvas {

    pub fn reseed(&mut self) -> bool {
        let seeds = seed_cluster(&self.graph);
        for &(key, pos) in &seeds {
            self.view.set_position(key, pos);
        }
        if self.physics_paused {
            self.paused_positions = Some(seeds.clone());
        }
        self.reset_frame_time();
        self.physics.reset_field_runtime(seeds);
        self.settle_physics(SETTLE_TICKS);
        true
    }

    pub fn pin_focused(&mut self) -> bool {
        let Some(key) = self.focused_key() else {
            return false;
        };
        self.pin_key(key)
    }

    pub(crate) fn pin_key(&mut self, key: NodeKey) -> bool {
        if !self.permits(key, ArrangementAction::Pin) {
            return false;
        }
        let Some(position) = self.view.position_of(key) else {
            return false;
        };
        self.pinned_nodes.insert(key);
        self.place_pinned_node(key, position);
        true
    }

    pub fn nudge_focused(&mut self, dx: f32, dy: f32) -> bool {
        let Some(key) = self.focused_key() else {
            return false;
        };
        if !self.permits(key, ArrangementAction::Drag) {
            return false;
        }
        let Some(position) = self.view.position_of(key) else {
            return false;
        };
        let next = Point2D::new(position.x + dx, position.y + dy);
        self.pinned_nodes.insert(key);
        self.place_pinned_node(key, next);
        self.settle_physics(SETTLE_TICKS / 3);
        true
    }

    pub fn dragging_node(&self) -> Option<uuid::Uuid> {
        let key = self.drag?.node;
        self.graph.get_node(key).map(|node| node.id)
    }

    pub fn nudge_focused_screen(&mut self, dx: f32, dy: f32) -> bool {
        let zoom = self.camera.zoom.max(f32::EPSILON);
        self.nudge_focused(dx / zoom, dy / zoom)
    }

    pub fn release_focused(&mut self) -> bool {
        let Some(key) = self.focused_key() else {
            return false;
        };
        if !self.pinned_nodes.remove(&key) {
            return false;
        }
        self.physics.unpin(key);
        self.sync_arrangement_roles();
        self.settle_physics(SETTLE_TICKS / 3);
        true
    }

    pub(crate) fn release_dragged(&mut self, node: NodeKey) {
        let role = self.arrangement_role_of(node);
        if role != Role::Pinned {
            self.physics.unpin(node);
            if let Some(at) = self.view.position_of(node) {
                self.reset_frame_time();
                self.physics.seed(vec![(node, at)]);
            }
        }
        if role == Role::Anchored && self.physics_paused {
            self.jump_home(node);
        }
        self.sync_arrangement_roles();
        self.settle_physics(SETTLE_TICKS / 3);
    }

    pub(crate) fn place_pinned_node(&mut self, node: NodeKey, world: Point2D<f32>) {
        self.physics.pin(node, world);
        self.view.set_position(node, world);
        if self.arrangement_role_of(node) != Role::Anchored
            && let Some(positions) = self.strategy_positions.as_mut()
            && let Some((_, position)) = positions.iter_mut().find(|(key, _)| *key == node)
        {
            *position = PortablePoint::new(world.x, world.y);
        }
        if let Some(positions) = self.paused_positions.as_mut()
            && let Some((_, position)) = positions.iter_mut().find(|(key, _)| *key == node)
        {
            *position = PortablePoint::new(world.x, world.y);
        }
    }

    pub fn visit(&mut self, url: &str) -> NodeKey {
        if let Some((key, _)) = self.graph.get_node_by_url(url) {
            let _ = apply_graph_delta(&mut self.graph, GraphDelta::TouchNodeLastVisited { key });
            self.select_only(key);
            return key;
        }
        let from = self.selected.iter().copied().next();
        self.mint_node(from, url)
    }

    pub fn open_member_as_new_node(&mut self, origin: Option<uuid::Uuid>, url: &str) -> uuid::Uuid {
        let origin_key = origin
            .and_then(|m| self.graph.get_node_by_id(m))
            .map(|(k, _)| k);
        let key = self.mint_node(origin_key, url);
        self.graph
            .get_node(key)
            .map(|n| n.id)
            .expect("a freshly minted node has an id")
    }

    pub fn node_at_screen(&self, sx: f32, sy: f32) -> Option<uuid::Uuid> {
        self.pick_at((sx, sy))
            .and_then(|key| self.graph.get_node(key).map(|n| n.id))
    }

    pub fn recover_node(
        &mut self,
        id: uuid::Uuid,
        url: &str,
        title: Option<&str>,
        tags: &[String],
    ) -> uuid::Uuid {
        if let Some(key) = self.graph.get_node_key_by_id(id) {
            self.select_only(key);
            return id;
        }
        let key = self.mint_node_as(None, url, id);
        if let Some(title) = title.filter(|t| !t.is_empty()) {
            let _ = apply_graph_delta(
                &mut self.graph,
                GraphDelta::SetNodeTitle {
                    key,
                    title: title.to_string(),
                },
            );
        }
        for tag in tags {
            let _ = apply_graph_delta(
                &mut self.graph,
                GraphDelta::InsertNodeTag {
                    key,
                    tag: tag.clone(),
                },
            );
        }
        self.graph
            .get_node(key)
            .map(|n| n.id)
            .expect("a freshly minted node has an id")
    }

    pub fn add_node_at(&mut self, content_band_xy: (f32, f32), url: &str) -> uuid::Uuid {
        let world = self.screen_to_world(content_band_xy);
        let key = self.mint_node_at(world, url);
        self.graph
            .get_node(key)
            .map(|n| n.id)
            .expect("a freshly minted node has an id")
    }

    pub fn add_field_at(&mut self, content_band_xy: (f32, f32)) -> uuid::Uuid {
        let world = self.screen_to_world(content_band_xy);
        let radius = DEFAULT_FIELD_RADIUS;
        let uuid = uuid::Uuid::new_v4();
        let id = FieldId::from_uuid(uuid);
        let definition = FieldDefinition::Scalar(ScalarField::disk_at(
            world.x,
            world.y,
            radius,
            Falloff::Smoothstep,
        ));
        let extent = FieldExtent::Region {
            min_x: world.x - radius,
            min_y: world.y - radius,
            max_x: world.x + radius,
            max_y: world.y + radius,
        };
        let _ = apply_graph_delta(
            &mut self.graph,
            GraphDelta::AddField {
                field: Field::new(id, definition).with_extent(extent),
            },
        );
        let coupling = Coupling::new(
            CouplingId::from_uuid(uuid::Uuid::new_v4()),
            id,
            NodeSelector::All,
            CouplingResponse::RepelFromMax,
            DEFAULT_FIELD_STRENGTH,
        );
        let _ = apply_graph_delta(&mut self.graph, GraphDelta::AddCoupling { coupling });
        self.rebuild_coupling_forces();
        self.settle_physics(SETTLE_TICKS);
        uuid
    }

    pub fn field_strength(&self, id: FieldId) -> Option<f32> {
        self.graph.field_coupling_strength(id)
    }

    pub fn set_field_strength(&mut self, id: FieldId, strength: f32) -> bool {
        let changed = matches!(
            apply_graph_delta(
                &mut self.graph,
                GraphDelta::SetFieldCouplingStrength {
                    field: id,
                    strength
                },
            ),
            GraphDeltaResult::FieldChanged(true)
        );
        if changed {
            self.rebuild_coupling_forces();
            self.settle_physics(SETTLE_TICKS);
        }
        changed
    }

    pub fn toggle_physics_paused(&mut self) {
        self.set_physics_paused(!self.physics_paused);
    }

    pub fn set_physics_paused(&mut self, paused: bool) {
        self.set_paused(paused, true);
    }

    pub(crate) fn set_physics_paused_quietly(&mut self, paused: bool) {
        self.set_paused(paused, false);
    }

    fn set_paused(&mut self, paused: bool, by_role: bool) {
        self.reset_frame_time();
        self.cancel_pick_resume();
        self.unpark();
        if paused != self.physics_paused {
            self.apply_strategy_to_view();
            let mut positions: Vec<_> = self.view.positions().collect();
            if paused && by_role {
                positions = self.stop_placement(&positions);
                for &(key, at) in &positions {
                    self.view.set_position(key, at);
                }
            }
            self.reset_frame_time();
            self.physics.seed(positions.clone());
            self.paused_positions = paused.then_some(positions);
        }
        self.physics_paused = paused;
        self.sync_arrangement_roles();
        if self.physics_paused {
            self.reset_frame_time();
            self.physics.halt();
        } else {
            self.settle_physics(u32::MAX);
        }
    }

    pub fn physics_paused(&self) -> bool {
        self.physics_paused
    }

    pub fn set_physics_damping(&mut self, damping: f32) {
        self.physics.set_linear_damping(damping);
        self.note_physics_damping(damping);
        self.settle_physics(SETTLE_TICKS / 3);
    }

    pub(crate) fn settle_physics(&mut self, ticks: u32) {
        self.unpark();
        if !self.physics_paused {
            self.physics.settle(ticks);
        }
    }

    fn mint_node_at(&mut self, seed: Point2D<f32>, url: &str) -> NodeKey {
        let key = graph_apply::add_node(
            &mut self.graph,
            Some(uuid::Uuid::new_v4()),
            url.to_string(),
            PortablePoint::new(seed.x, seed.y),
        );
        let _ = apply_graph_delta(
            &mut self.graph,
            GraphDelta::NavigateNode {
                key,
                url: url.to_string(),
            },
        );
        self.graph.derive_containment_for(key);
        self.reconcile_derived();
        self.view.set_position(key, seed);
        self.reset_frame_time();
        self.physics.seed(vec![(key, seed)]);
        self.select_only(key);
        self.settle_physics(SETTLE_TICKS);
        key
    }

    fn mint_node(&mut self, origin: Option<NodeKey>, url: &str) -> NodeKey {
        self.mint_node_as(origin, url, uuid::Uuid::new_v4())
    }

    fn mint_node_as(&mut self, origin: Option<NodeKey>, url: &str, id: uuid::Uuid) -> NodeKey {
        self.mint_node_as_with_transition(
            origin,
            url,
            id,
            kernel::graph::NodeHistoryTransitionKind::UrlTyped,
        )
    }

    fn mint_node_as_with_transition(
        &mut self,
        origin: Option<NodeKey>,
        url: &str,
        id: uuid::Uuid,
        transition: kernel::graph::NodeHistoryTransitionKind,
    ) -> NodeKey {
        let anchor = origin
            .and_then(|k| self.view.position_of(k))
            .unwrap_or(Point2D::new(0.0, 0.0));
        let seed = Point2D::new(anchor.x + 12.0, anchor.y + 12.0);
        let key = graph_apply::add_node(
            &mut self.graph,
            Some(id),
            url.to_string(),
            PortablePoint::new(seed.x, seed.y),
        );
        if let Some(origin) = origin {
            let _ = apply_graph_delta(
                &mut self.graph,
                GraphDelta::BranchHistory {
                    child: key,
                    parent: origin,
                },
            );
        }
        apply_graph_delta(
            &mut self.graph,
            GraphDelta::NavigateNodeWithTransition {
                key,
                url: url.to_string(),
                transition,
            },
        );
        if let Some(origin) = origin {
            let _ = graph_apply::assert_relation(&mut self.graph, origin, key, hyperlink());
        }
        self.graph.derive_containment_for(key);
        self.reconcile_derived();
        self.view.set_position(key, seed);
        self.reset_frame_time();
        self.physics.seed(vec![(key, seed)]);
        self.select_only(key);
        self.settle_physics(SETTLE_TICKS);
        key
    }
}

#[cfg(test)]
#[path = "input_tests.rs"]
mod tests;

#[path = "input/pointer.rs"]
mod pointer;

#[path = "input/link.rs"]
mod link;
