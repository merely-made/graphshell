use super::*;

impl Canvas {
    pub fn set_ctrl(&mut self, ctrl: bool) {
        self.ctrl = ctrl;
    }

    pub fn set_shift(&mut self, shift: bool) {
        self.shift = shift;
    }

    pub fn set_alt(&mut self, alt: bool) {
        self.alt = alt;
    }

    pub fn cursor_moved(&mut self, x: f32, y: f32) -> bool {
        let new = (x, y);
        let mut redraw = false;
        if let Some(prev) = self.middle_drag {
            let d = (new.0 - prev.0, new.1 - prev.1);
            self.camera.offset.0 += d.0;
            self.camera.offset.1 += d.1;
            self.pan_velocity = d;
            self.middle_drag = Some(new);
            redraw = true;
        }
        if let Some(mut press) = self.empty_press {
            if !press.panning && (new.0 - press.press.0).hypot(new.1 - press.press.1) > CLICK_SLOP {
                press.panning = true;
                self.follow = false;
                self.pan_velocity = (0.0, 0.0);
            }
            if press.panning {
                let d = (new.0 - press.last.0, new.1 - press.last.1);
                self.camera.offset.0 += d.0;
                self.camera.offset.1 += d.1;
                self.pan_velocity = d;
                press.last = new;
                redraw = true;
            }
            self.empty_press = Some(press);
        }
        if let Some(prev) = self.orbit_drag {
            let (dx, dy) = (new.0 - prev.0, new.1 - prev.1);
            self.orbit_by(dx * ORBIT_YAW_PER_PX);
            self.set_tilt(self.camera.tilt - dy * ORBIT_TILT_PER_PX);
            self.orbit_drag = Some(new);
            self.cursor = new;
            return true;
        }
        if let Some(mut d) = self.drag {
            let was_moved = d.moved;
            if !d.moved
                && (new.0 - d.press.0).hypot(new.1 - d.press.1) > CLICK_SLOP
                && self.permits(d.node, ArrangementAction::Drag)
            {
                d.moved = true;
            }
            if d.moved {
                if !was_moved {
                    self.unpark();
                    self.physics.set_dragging(true);
                    self.follow = false;
                }
                let world = self.screen_to_world(new);
                self.place_pinned_node(d.node, world);
                redraw = true;
            }
            self.drag = Some(d);
        }
        self.cursor = new;
        if self.dragging_field() {
            self.drag_field_to(new);
            redraw = true;
        } else if self.update_active_field(new) {
            redraw = true;
        }
        if self.marquee.is_some() {
            redraw = true;
        }
        redraw
    }

    pub fn wheel(&mut self, dx: f32, dy: f32) -> bool {
        self.follow = false;
        if self.ctrl {
            let factor = ZOOM_STEP.powf(dy / WHEEL_PAN_SCALE);
            self.zoom_at(self.cursor, factor);
        } else {
            self.pan_velocity.0 += dx;
            self.pan_velocity.1 += dy;
        }
        true
    }

    pub(crate) fn pick_at(&self, cursor: (f32, f32)) -> Option<NodeKey> {
        let point = Point2D::new(cursor.0, cursor.1);
        let projector = Projector::new(self.camera)?;
        let table = self.fresh_looks();
        self.view
            .positions()
            .filter_map(|(key, pos)| {
                let look = match table {
                    Some(table) => *table.look(key)?,
                    None => {
                        self.graph.get_node(key)?;
                        self.node_look(key)
                    },
                };
                let solid = look.solid(self.graph_grammar, self.attention_of_key(key));
                let body = projector.place(PortablePoint::new(pos.x, pos.y), solid)?;
                (body.contains_screen(point) && self.node_visible_in_canvas(key))
                    .then_some((key, body.depth))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
            .map(|(key, _)| key)
    }

    pub fn pointer_down(&mut self, button: PointerButton, x: f32, y: f32) -> bool {
        self.cursor = (x, y);
        self.self_link_press = None;
        match button {
            PointerButton::Middle => {
                self.follow = false;
                self.middle_drag = Some(self.cursor);
                self.pan_velocity = (0.0, 0.0);
            },
            PointerButton::Left => {
                if self.alt {
                    self.follow = false;
                    self.orbit_drag = Some(self.cursor);
                } else if let Some(fold) = self.fold_stand_in_at_screen(self.cursor) {
                    self.fold_press = Some((fold, self.cursor));
                } else if let Some(appearance) = if self.shift {
                    None
                } else {
                    link_hit_test_segments_mapped(
                        self.link_segments_at_cursor(),
                        Point2D::new(self.cursor.0, self.cursor.1),
                        EDGE_PICK_TOL,
                        |key| self.node_visible_in_canvas(key),
                        |segment| segment.appearance.display_from == segment.appearance.display_to,
                        |point| self.project_link_point(point),
                    )
                } {
                    self.self_link_press = Some((appearance, self.cursor));
                } else if let Some(node) = self.pick_at(self.cursor) {
                    self.drag = Some(Drag {
                        node,
                        press: self.cursor,
                        moved: false,
                    });
                } else if self.begin_mosaic_group_press() {
                } else if self.begin_field_drag(self.screen_to_world(self.cursor)) {
                } else {
                    self.empty_press = Some(EmptyPress {
                        press: self.cursor,
                        last: self.cursor,
                        panning: false,
                    });
                }
            },
            PointerButton::Right => {
                self.marquee = Some(self.cursor);
            },
        }
        false
    }

    pub fn left_panning(&self) -> bool {
        self.empty_press.is_some_and(|press| press.panning)
    }

    pub fn take_context_request(&mut self) -> Option<ContextRequest> {
        self.context_request.take()
    }

    pub fn pointer_cancel(&mut self) -> bool {
        let drag = self.drag.take();
        let mut changed = drag.is_some();
        if let Some(drag) = drag.filter(|drag| drag.moved) {
            self.physics.set_dragging(false);
            self.release_dragged(drag.node);
        }
        changed |= self.middle_drag.take().is_some();
        changed |= self.orbit_drag.take().is_some();
        changed |= self.empty_press.take().is_some();
        changed |= self.marquee.take().is_some();
        changed |= self.fold_press.take().is_some();
        changed |= self.mosaic.group_press.take().is_some();
        if self.end_field_drag() {
            self.settle_physics(SETTLE_TICKS / 3);
            changed = true;
        }
        changed |= self.pan_velocity != (0.0, 0.0);
        self.pan_velocity = (0.0, 0.0);
        self.ctrl = false;
        self.shift = false;
        self.alt = false;
        changed
    }

    pub fn pointer_up(&mut self, button: PointerButton, x: f32, y: f32) -> bool {
        self.cursor = (x, y);
        match button {
            PointerButton::Middle => {
                self.middle_drag = None;
                false
            },
            PointerButton::Left => {
                if self.orbit_drag.take().is_some() {
                    return true;
                }
                if let Some((fold, press)) = self.fold_press.take() {
                    if (self.cursor.0 - press.0).hypot(self.cursor.1 - press.1) <= CLICK_SLOP {
                        return self.expand_fold(&fold);
                    }
                    return true;
                }
                if let Some((appearance, press)) = self.self_link_press.take() {
                    if (self.cursor.0 - press.0).hypot(self.cursor.1 - press.1) <= CLICK_SLOP {
                        self.selected.clear();
                        self.selected_links.clear();
                        self.selected_link_appearances.clear();
                        self.selected_links.insert(appearance.key.clone());
                        self.selected_link_appearances.insert(
                            appearance.key,
                            (appearance.display_from, appearance.display_to),
                        );
                    }
                    return true;
                }
                if self.end_field_drag() {
                    self.settle_physics(SETTLE_TICKS / 3);
                    return true;
                }
                if self.end_mosaic_group_press() {
                    return true;
                }
                if let Some(d) = self.drag.take() {
                    if d.moved {
                        self.physics.set_dragging(false);
                        self.release_dragged(d.node);
                        self.mosaic_drop(d.node);
                    } else if self.shift {
                        self.sync_attention();
                        if !self.selected.remove(&d.node) {
                            self.selected.insert(d.node);
                        }
                        self.selected_links.clear();
                        self.selected_link_appearances.clear();
                    } else {
                        self.select_only(d.node);
                    }
                    true
                } else if let Some(press) = self.empty_press.take() {
                    if !press.panning && !self.shift {
                        self.bare_empty_click();
                    }
                    true
                } else {
                    false
                }
            },
            PointerButton::Right => {
                let Some(origin) = self.marquee.take() else {
                    return false;
                };
                if (self.cursor.0 - origin.0).hypot(self.cursor.1 - origin.1) > CLICK_SLOP {
                    self.rect_select(origin);
                    true
                } else {
                    self.context_request = Some(ContextRequest {
                        at: self.cursor,
                        node: self
                            .pick_at(self.cursor)
                            .and_then(|key| self.graph.get_node(key))
                            .map(|node| node.id),
                    });
                    false
                }
            },
        }
    }

    pub(super) fn rect_select(&mut self, origin: (f32, f32)) {
        let region = Box2D::from_points([
            Point2D::new(origin.0, origin.1),
            Point2D::new(self.cursor.0, self.cursor.1),
        ]);
        let sel: std::collections::HashSet<_> = self
            .view
            .positions()
            .filter(|(key, _)| self.node_visible_in_canvas(*key))
            .filter_map(|(key, pos)| {
                let body = self.node_billboard_at(key, PortablePoint::new(pos.x, pos.y))?;
                region.contains(body.center).then_some(key)
            })
            .collect();
        self.sync_attention();
        self.selected = sel;
        let appearances = links_in_rect_segments_mapped(
            self.rendered_link_segments_in(Some(self.world_region(region))),
            region,
            |key| self.node_visible_in_canvas(key),
            |point| self.project_link_point(point),
        );
        self.selected_links = appearances.iter().map(|item| item.key.clone()).collect();
        self.selected_link_appearances = appearances
            .into_iter()
            .map(|item| (item.key, (item.display_from, item.display_to)))
            .collect();
    }

    fn link_segments_at_cursor(&self) -> Vec<LinkAppearanceSegment> {
        let near = Point2D::new(self.cursor.0, self.cursor.1);
        let near = Box2D::new(near, near).inflate(EDGE_PICK_TOL, EDGE_PICK_TOL);
        self.rendered_link_segments_in(Some(self.world_region(near)))
    }

    pub(super) fn project_link_point(&self, point: Point2D<f32>) -> Point2D<f32> {
        let (x, y) = self.camera.to_screen(PortablePoint::new(point.x, point.y));
        Point2D::new(x, y)
    }

    pub(super) fn bare_empty_click(&mut self) {
        self.sync_attention();
        self.selected.clear();
        self.selected_links.clear();
        self.selected_link_appearances.clear();
        if let Some(appearance) = link_hit_test_segments_mapped(
            self.link_segments_at_cursor(),
            Point2D::new(self.cursor.0, self.cursor.1),
            EDGE_PICK_TOL,
            |key| self.node_visible_in_canvas(key),
            |_| true,
            |point| self.project_link_point(point),
        ) {
            self.selected_links.insert(appearance.key.clone());
            self.selected_link_appearances.insert(
                appearance.key,
                (appearance.display_from, appearance.display_to),
            );
        }
    }
}
