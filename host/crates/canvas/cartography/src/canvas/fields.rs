use std::collections::HashSet;

use euclid::default::Point2D;
use kernel::graph::apply::{GraphDelta, GraphDeltaResult, apply_graph_delta};
use kernel::graph::{Falloff, Field, FieldDefinition, FieldExtent, FieldId, ScalarField};
use seiche::CouplingForce;

use super::Canvas;

const FIELD_HANDLE_REACH: f32 = 22.0;

const FIELD_MIN_SIZE: f32 = 28.0;

#[derive(Clone, Copy)]
pub(crate) enum FieldHandle {
    Move,
    Resize { left: bool, top: bool },
}

#[derive(Clone, Copy)]
pub(crate) struct FieldDrag {
    id: FieldId,
    handle: FieldHandle,
    press_world: Point2D<f32>,
    orig: [f32; 4],
}

impl Canvas {
    pub(crate) fn rebuild_coupling_forces(&mut self) {
        let forces: Vec<CouplingForce> = self
            .graph
            .couplings()
            .filter_map(|c| {
                if !self.graph.field(c.field).is_some_and(|f| f.is_active()) {
                    return None;
                }
                crate::canvas::seiche_bridge::coupling_force_from_graph(c, &self.graph)
            })
            .collect();
        self.physics.set_coupling_forces(forces);
    }

    pub fn field_at_screen(&self, sx: f32, sy: f32) -> Option<FieldId> {
        self.field_at_world(self.screen_to_world((sx, sy)))
    }

    pub fn delete_field(&mut self, id: FieldId) {
        let retired = matches!(
            apply_graph_delta(&mut self.graph, GraphDelta::RetireField { id }),
            GraphDeltaResult::FieldChanged(true)
        );
        if retired {
            if self.active_field == Some(id) {
                self.active_field = None;
            }
            self.hidden_fields.remove(&id);
            self.rebuild_coupling_forces();
            self.physics.settle(crate::canvas::SETTLE_TICKS / 3);
        }
    }

    pub(crate) fn active_field(&self) -> Option<FieldId> {
        self.active_field
    }

    pub(crate) fn hidden_field_ids(&self) -> &HashSet<FieldId> {
        &self.hidden_fields
    }

    fn field_at_world(&self, world: Point2D<f32>) -> Option<FieldId> {
        let mut hit = None;
        for field in self.graph.fields() {
            if !field.is_active() || self.hidden_fields.contains(&field.id) {
                continue;
            }
            let FieldExtent::Region {
                min_x,
                min_y,
                max_x,
                max_y,
            } = field.extent
            else {
                continue;
            };
            if world.x >= min_x && world.x <= max_x && world.y >= min_y && world.y <= max_y {
                hit = Some(field.id);
            }
        }
        hit
    }

    pub(crate) fn update_active_field(&mut self, screen_xy: (f32, f32)) -> bool {
        let off = screen_xy.0 < 0.0
            || screen_xy.0 > self.view_w as f32
            || screen_xy.1 < 0.0
            || screen_xy.1 > self.view_h as f32;
        let next = if off {
            None
        } else {
            self.field_at_world(self.screen_to_world(screen_xy))
        };
        let changed = next != self.active_field;
        self.active_field = next;
        changed
    }

    pub fn field_visible(&self, id: FieldId) -> bool {
        !self.hidden_fields.contains(&id)
    }

    pub fn toggle_field_visible(&mut self, id: FieldId) -> bool {
        if self.hidden_fields.remove(&id) {
            true
        } else {
            self.hidden_fields.insert(id);
            if self.active_field == Some(id) {
                self.active_field = None;
            }
            false
        }
    }

    pub fn center_on_field(&mut self, id: FieldId) -> bool {
        let Some(field) = self.graph.field(id) else {
            return false;
        };
        let FieldExtent::Region {
            min_x,
            min_y,
            max_x,
            max_y,
        } = field.extent
        else {
            return false;
        };
        let (cx, cy) = ((min_x + max_x) / 2.0, (min_y + max_y) / 2.0);
        self.follow = false;
        self.camera.offset.0 = self.view_w as f32 / 2.0 - cx * self.camera.zoom;
        self.camera.offset.1 = self.view_h as f32 / 2.0 - cy * self.camera.zoom;
        self.hidden_fields.remove(&id);
        true
    }

    pub fn clear_active_field(&mut self) -> bool {
        let changed = self.active_field.is_some();
        self.active_field = None;
        changed
    }

    fn field_handle_at(&self, world: Point2D<f32>) -> Option<(FieldId, FieldHandle)> {
        let mut hit = None;
        for field in self.graph.fields() {
            if !field.is_active() || self.hidden_fields.contains(&field.id) {
                continue;
            }
            let FieldExtent::Region {
                min_x,
                min_y,
                max_x,
                max_y,
            } = field.extent
            else {
                continue;
            };
            if world.x < min_x || world.x > max_x || world.y < min_y || world.y > max_y {
                continue;
            }
            let near_left = world.x - min_x <= FIELD_HANDLE_REACH;
            let near_right = max_x - world.x <= FIELD_HANDLE_REACH;
            let near_top = world.y - min_y <= FIELD_HANDLE_REACH;
            let near_bottom = max_y - world.y <= FIELD_HANDLE_REACH;
            if !(near_left || near_right || near_top || near_bottom) {
                continue;
            }
            let handle = if (near_left || near_right) && (near_top || near_bottom) {
                FieldHandle::Resize {
                    left: near_left,
                    top: near_top,
                }
            } else {
                FieldHandle::Move
            };
            hit = Some((field.id, handle));
        }
        hit
    }

    pub(crate) fn begin_field_drag(&mut self, world: Point2D<f32>) -> bool {
        let Some((id, handle)) = self.field_handle_at(world) else {
            return false;
        };
        let Some(field) = self.graph.field(id) else {
            return false;
        };
        let FieldExtent::Region {
            min_x,
            min_y,
            max_x,
            max_y,
        } = field.extent
        else {
            return false;
        };
        self.active_field = Some(id);
        self.field_drag = Some(FieldDrag {
            id,
            handle,
            press_world: world,
            orig: [min_x, min_y, max_x, max_y],
        });
        true
    }

    pub fn dragging_field(&self) -> bool {
        self.field_drag.is_some()
    }

    pub(crate) fn drag_field_to(&mut self, screen_xy: (f32, f32)) {
        let Some(fd) = self.field_drag else {
            return;
        };
        let world = self.screen_to_world(screen_xy);
        let dx = world.x - fd.press_world.x;
        let dy = world.y - fd.press_world.y;
        let [omin_x, omin_y, omax_x, omax_y] = fd.orig;
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (omin_x, omin_y, omax_x, omax_y);
        match fd.handle {
            FieldHandle::Move => {
                min_x += dx;
                max_x += dx;
                min_y += dy;
                max_y += dy;
            },
            FieldHandle::Resize { left, top } => {
                if left {
                    min_x = omin_x + dx;
                } else {
                    max_x = omax_x + dx;
                }
                if top {
                    min_y = omin_y + dy;
                } else {
                    max_y = omax_y + dy;
                }
                if min_x > max_x {
                    std::mem::swap(&mut min_x, &mut max_x);
                }
                if min_y > max_y {
                    std::mem::swap(&mut min_y, &mut max_y);
                }
                if max_x - min_x < FIELD_MIN_SIZE {
                    max_x = min_x + FIELD_MIN_SIZE;
                }
                if max_y - min_y < FIELD_MIN_SIZE {
                    max_y = min_y + FIELD_MIN_SIZE;
                }
            },
        }
        self.reshape_field(fd.id, min_x, min_y, max_x, max_y);
    }

    pub(crate) fn end_field_drag(&mut self) -> bool {
        self.field_drag.take().is_some()
    }

    fn reshape_field(&mut self, id: FieldId, min_x: f32, min_y: f32, max_x: f32, max_y: f32) {
        let Some(old) = self.graph.field(id) else {
            return;
        };
        let name = old.name.clone();
        let falloff = match &old.definition {
            FieldDefinition::Scalar(ScalarField::Disk { falloff, .. }) => *falloff,
            _ => Falloff::Smoothstep,
        };
        let (cx, cy) = ((min_x + max_x) / 2.0, (min_y + max_y) / 2.0);
        let radius = ((max_x - min_x).min(max_y - min_y) / 2.0).max(1.0);
        let definition = FieldDefinition::Scalar(ScalarField::disk_at(cx, cy, radius, falloff));
        let extent = FieldExtent::Region {
            min_x,
            min_y,
            max_x,
            max_y,
        };
        let mut field = Field::new(id, definition).with_extent(extent);
        if let Some(name) = name {
            field = field.with_name(name);
        }
        let _ = apply_graph_delta(&mut self.graph, GraphDelta::AddField { field });
        self.rebuild_coupling_forces();
    }
}
