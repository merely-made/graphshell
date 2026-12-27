use super::*;
use scenery::{Button, Input, Modifiers, Phase, SelectMode, Target, ViewRequest};
use sceno::Vec2;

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

    pub fn map_gesture_defaults() -> scenery::GestureSettings {
        let mut settings = scenery::GestureSettings::default();
        settings.wheel.plain = scenery::gesture::WheelUse::Pan;
        settings
    }

    pub fn set_map_gestures(&mut self, settings: scenery::GestureSettings) {
        self.pointer_cancel();
        self.map_gestures.set_settings(settings);
    }

    fn held(&self) -> Modifiers {
        Modifiers {
            ctrl: self.ctrl,
            shift: self.shift,
            alt: self.alt,
            meta: false,
        }
    }

    pub fn cursor_moved(&mut self, x: f32, y: f32) -> bool {
        self.cursor = (x, y);
        let mut redraw = self.map_gestures.is_pressed()
            && self.gesture(Input::Move {
                pointer: 1,
                at: Vec2::new(x, y),
                held: self.held(),
            });
        if self.dragging_field() {
            self.drag_field_to(self.cursor);
            redraw = true;
        } else if self.update_active_field(self.cursor) {
            redraw = true;
        }
        redraw
    }

    pub fn wheel(&mut self, dx: f32, dy: f32) -> bool {
        self.follow = false;
        self.map_gestures.set_fitted_zoom(Some(self.min_zoom()));
        self.gesture(Input::Wheel {
            at: Vec2::new(self.cursor.0, self.cursor.1),
            delta: Vec2::new(-dx, -dy),
            held: self.held(),
        })
    }

    pub fn pointer_down(&mut self, button: PointerButton, x: f32, y: f32) -> bool {
        self.cursor = (x, y);
        self.self_link_press = None;
        // Graph decorations intercept only the presses they own.
        if button == PointerButton::Left && !self.alt {
            if let Some(fold) = self.fold_stand_in_at_screen(self.cursor) {
                self.fold_press = Some((fold, self.cursor));
                return false;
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
                return false;
            }
        }
        let button = match button {
            PointerButton::Left => Button::Left,
            PointerButton::Middle => Button::Middle,
            PointerButton::Right => Button::Right,
        };
        self.gesture(Input::Down {
            pointer: 1,
            kind: scenery::PointerKind::Mouse,
            button,
            at: Vec2::new(x, y),
            held: self.held(),
            time: 0,
        });
        if button == Button::Left && !self.alt {
            match self.map_gestures.pressed_target() {
                Some(Target::Item(item)) => {
                    if let Some(node) = self.current_page(item) {
                        self.drag = Some(Drag {
                            node,
                            instance: item.id,
                            moved: false,
                        });
                    }
                },
                Some(Target::Ground(_))
                    if self.begin_mosaic_group_press()
                        || self.begin_field_drag(self.screen_to_world(self.cursor)) =>
                {
                    self.map_gestures.cancel();
                },
                _ => {},
            }
        }
        false
    }

    pub fn left_panning(&self) -> bool {
        self.map_gestures.is_panning(1)
    }

    pub fn take_context_request(&mut self) -> Option<ContextRequest> {
        self.context_request.take()
    }

    pub fn pointer_cancel(&mut self) -> bool {
        let mut changed = self.map_gestures.is_pressed() || self.map_gestures.is_gliding();
        self.map_gestures.cancel();
        changed |= self.finish_pointer_move(false);
        changed |= self.marquee.take().is_some();
        changed |= self.fold_press.take().is_some();
        changed |= self.self_link_press.take().is_some();
        changed |= self.mosaic.group_press.take().is_some();
        if self.end_field_drag() {
            self.settle_physics(SETTLE_TICKS / 3);
            changed = true;
        }
        self.ctrl = false;
        self.shift = false;
        self.alt = false;
        changed
    }

    pub fn pointer_up(&mut self, button: PointerButton, x: f32, y: f32) -> bool {
        self.cursor = (x, y);
        if button == PointerButton::Left {
            if let Some((fold, press)) = self.fold_press.take() {
                if (self.cursor.0 - press.0).hypot(self.cursor.1 - press.1)
                    <= self.map_gestures.settings().click_slop
                {
                    return self.expand_fold(&fold);
                }
                return true;
            }
            if let Some((appearance, press)) = self.self_link_press.take() {
                if (self.cursor.0 - press.0).hypot(self.cursor.1 - press.1)
                    <= self.map_gestures.settings().click_slop
                {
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
        }
        let used = self.gesture(Input::Up {
            pointer: 1,
            at: Vec2::new(x, y),
            held: self.held(),
            time: 0,
        });
        // Map permits selection even where its move action is withdrawn.
        // A refused drag remains a click on the original live occurrence.
        if let Some(d) = self
            .drag
            .filter(|d| !d.moved && !self.permits(d.node, ArrangementAction::Drag))
        {
            self.apply_map_request(ViewRequest::Select {
                target: Target::Item(self.map_scene.reference(d.instance)),
                mode: if self.shift {
                    SelectMode::Toggle
                } else {
                    SelectMode::Replace
                },
            });
        }
        self.finish_pointer_move(false);
        self.marquee = None;
        used && button != PointerButton::Middle && self.context_request.is_none()
    }

    pub(in crate::canvas) fn finish_pointer_move(&mut self, drop: bool) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        if drag.moved {
            self.physics.set_dragging(false);
            if !self.map_focus_active() && !self.map_scene.projected(drag.instance) {
                self.release_dragged(drag.node);
                if drop {
                    self.mosaic_drop(drag.node);
                }
            }
        }
        true
    }

    fn gesture(&mut self, input: Input) -> bool {
        let preview = self.map_preview();
        let view = preview
            .as_ref()
            .unwrap_or_else(|| self.map_scene.input_view(self.camera.shared()));
        let Ok(handled) = self
            .map_gestures
            .handle(view.stamp(), &input, view, &scenery::NoSlots)
        else {
            return false;
        };
        for request in handled.requests {
            self.apply_map_request(request);
        }
        handled.used
    }

    pub(in crate::canvas) fn advance_map_glide(&mut self) -> bool {
        if !self.map_gestures.is_gliding() {
            return false;
        }
        let view = self.map_scene.input_view(self.camera.shared());
        if let Some(request) = self.map_gestures.step(view) {
            self.apply_map_request(request);
            return true;
        }
        false
    }

    fn apply_map_request(&mut self, request: ViewRequest) {
        match request {
            ViewRequest::Camera(camera) => {
                self.follow = false;
                self.camera.offset = (camera.offset.x, camera.offset.y);
                self.camera.zoom = camera.zoom;
                self.camera.yaw = camera.yaw;
                self.camera.tilt = camera.tilt;
            },
            ViewRequest::BeginMove(item) => {
                let Some(node) = self
                    .current_page(item)
                    .filter(|&node| self.permits(node, ArrangementAction::Drag))
                else {
                    self.map_gestures.refuse_move();
                    return;
                };
                self.drag = Some(Drag {
                    node,
                    instance: item.id,
                    moved: true,
                });
                self.map_scene.focus_item(item.id);
                self.unpark();
                self.physics.set_dragging(true);
                self.follow = false;
            },
            ViewRequest::Move { item, to } => {
                if let Some(d) = self.drag.filter(|d| {
                    d.moved && d.instance == item.id && self.current_page(item) == Some(d.node)
                }) {
                    let world = PortablePoint::new(to.x, to.y);
                    if !self.move_presented_item(item.id, world) {
                        self.place_pinned_node(d.node, world)
                    }
                }
            },
            ViewRequest::EndMove(_) if self.drag.is_some_and(|d| d.moved) => {
                self.finish_pointer_move(true);
            },
            ViewRequest::CancelMove(_) => {
                self.finish_pointer_move(false);
            },
            ViewRequest::Select {
                target: Target::Item(item),
                mode,
            } => {
                let Some(node) = self.current_page(item) else {
                    return;
                };
                self.drag = None;
                self.map_scene.focus_item(item.id);
                if mode == SelectMode::Toggle {
                    self.sync_attention();
                    self.toggle_selected(node);
                    self.selected_links.clear();
                    self.selected_link_appearances.clear();
                } else {
                    self.select_only(node);
                }
            },
            ViewRequest::Select {
                target: Target::Ground(_),
                mode: SelectMode::Replace,
            } => self.bare_empty_click(),
            ViewRequest::Context { target, at } => {
                self.context_request = Some(ContextRequest {
                    at: (at.x, at.y),
                    node: target.item().and_then(|item| self.member_of_map_item(item)),
                });
            },
            ViewRequest::Marquee { rect, phase, mode } => {
                let far = Vec2::new(rect.origin.x + rect.size.w, rect.origin.y + rect.size.h);
                let other = |p: f32, lo: f32, hi: f32| {
                    if (p - hi).abs() < (p - lo).abs() {
                        lo
                    } else {
                        hi
                    }
                };
                match phase {
                    Phase::Going => {
                        self.marquee = Some((
                            other(self.cursor.0, rect.origin.x, far.x),
                            other(self.cursor.1, rect.origin.y, far.y),
                        ))
                    },
                    Phase::Done => self.select_region(rect, mode),
                    Phase::Cancelled => self.marquee = None,
                }
            },
            _ => {},
        }
    }

    #[cfg(test)]
    pub(super) fn rect_select(&mut self, origin: (f32, f32)) {
        let region = Box2D::from_points([
            Point2D::new(origin.0, origin.1),
            Point2D::new(self.cursor.0, self.cursor.1),
        ]);
        self.select_region(
            sceno::Rect::new(
                Vec2::new(region.min.x, region.min.y),
                sceno::Size2::new(region.width(), region.height()),
            ),
            SelectMode::Replace,
        )
    }

    fn select_region(&mut self, rect: sceno::Rect, mode: SelectMode) {
        let region = Box2D::new(
            Point2D::new(rect.origin.x, rect.origin.y),
            Point2D::new(rect.origin.x + rect.size.w, rect.origin.y + rect.size.h),
        );
        let preview = self.map_preview();
        let view = preview.as_ref().unwrap_or(self.map_scene.view());
        let mut sel: std::collections::HashSet<_> = view
            .items_within(rect, self.map_gestures.settings().marquee)
            .into_iter()
            .filter_map(|id| self.current_page(view.item_ref(id)))
            .collect();
        if mode == SelectMode::Toggle {
            sel = sel.symmetric_difference(&self.selected).copied().collect();
        }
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
