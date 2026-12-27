use std::time::Duration;

use super::super::coupling_paint::visual_overlays;
use super::super::elapsed::FrameElapsed;
use super::super::node_tier::ShownPages;
use super::*;

impl Canvas {
    pub(in super::super) fn frame_observed(
        &mut self,
        w: u32,
        h: u32,
        elapsed: Option<FrameElapsed>,
        observer: &mut impl super::super::frame_profile::Observer,
    ) -> (Scene, bool) {
        let (result, moving) = self.frame_layers(w, h, elapsed, observer, |viewport, layers| {
            composite_paint_layers(viewport, layers).map(|translated| translated.scene)
        });
        match result {
            Ok(scene) => { self.last_translation_error = None; (scene, moving) }
            Err(error) => { self.last_translation_error = Some(error); (Scene::new(w.max(1),h.max(1)), moving) }
        }
    }

    pub fn embedded_graph_paint(&mut self, w: u32, h: u32) -> Vec<PaintCmd> {
        self.reset_frame_time();
        self.frame_layers(w, h, None, &mut super::super::frame_profile::Unprofiled, |_, layers| {
            layers.iter().flat_map(|layer| layer.commands.iter())
                .filter(|cmd| !matches!(cmd, PaintCmd::DrawText(_)))
                .cloned().collect()
        }).0
    }

    fn frame_layers<R>(&mut self, w: u32, h: u32, elapsed: Option<FrameElapsed>,
        observer: &mut impl super::super::frame_profile::Observer,
        finish: impl FnOnce(DeviceIntSize, &[CompositeLayer<'_>]) -> R,
    ) -> (R, bool) {
        let (w, h) = (w.max(1), h.max(1));
        self.view_w = w;
        self.view_h = h;
        let viewport = DeviceIntSize::new(w as i32, h as i32);
        let dt = elapsed
            .as_ref()
            .map_or(seiche::TICK_DT, |elapsed| elapsed.physics.as_secs_f32());
        let presentation_dt = elapsed
            .as_ref()
            .map_or(Duration::from_secs_f32(seiche::TICK_DT), |elapsed| elapsed.presentation);

        self.update_node_document();
        let returning = self.advance_focus_return(dt);
        let tiered = self.gpu_node_tier_active() && !self.map_scene.has_projections() && !self.map_focus_active() && !returning;
        self.apply_forme_region();
        self.sync_attention();
        self.tend_link_suggestions();
        let settling = !self.map_focus_active() && !returning && self.step_physics(elapsed.as_ref());
        observer.mark(0);
        if let Some(sim) = self.ambient.as_mut() {
            sim.advance(1.0 / 60.0);
        }
        self.advance_roles();
        self.apply_forme_region();
        self.drain_community();
        if self.show_community_rings {
            self.ensure_community_fresh();
        }
        if self.show_bridge_rings {
            self.ensure_bridges_fresh();
        }
        self.sync_meaning();
        self.sync_affinity_force();
        if self.gloss_size_by_importance {
            self.recompute_importance();
        }
        let dragging = self.drag.is_some_and(|d| d.moved);
        if let Some(d) = self.drag {
            if d.moved {
                let at = self.screen_to_world(self.cursor);
                if !self.move_presented_item(d.instance, at) {
                    self.view.set_position(d.node, at);
                }
            }
        }
        if std::mem::take(&mut self.fit_visible_on_next_frame) {
            self.fit_visible();
        }
        let hand_panning = self.middle_drag.is_some() || self.left_panning();
        let gliding =
            !hand_panning && (self.pan_velocity.0.abs() > 0.05 || self.pan_velocity.1.abs() > 0.05);
        if gliding {
            self.camera.offset.0 += self.pan_velocity.0;
            self.camera.offset.1 += self.pan_velocity.1;
            self.pan_velocity.0 *= PAN_DECAY;
            self.pan_velocity.1 *= PAN_DECAY;
        } else if !hand_panning {
            self.pan_velocity = (0.0, 0.0);
        }
        let following = self.follow_step(dt);
        self.generation = self.generation.wrapping_add(1);

        self.refresh_looks();
        let folds = self.fold_projections();
        let shown = ShownPages {
            scope: self.scope.as_ref().map(|s| s.iter().copied().collect()),
            folded: folds.iter().flat_map(FoldProjection::hidden).collect(),
            fold_members: folds
                .iter()
                .flat_map(|fold| fold.members.iter().copied())
                .collect(),
        };
        let mut bodies = self.screen_bodies((w, h), |key| shown.page(key));
        let mut updates = gnode::ElementUpdates::default();
        if !self.render_gnodes_as_dom {
            self.label_bodies(&mut bodies);
            let chosen = self.seat_bodies(&mut bodies);
            updates = self.seat_elements(&bodies, &chosen);
        }
        observer.mark(1);

        let mut underlay =
            canvas_paint_list_empty(viewport, self.camera, &self.style, self.generation);
        underlay.splice_world_overlays(self.coupling_overlay(&bodies));
        underlay.splice_world_underlay(field_overlay(
            &self.graph,
            self.active_field(),
            self.hidden_field_ids(),
        ));
        underlay.splice_world_underlay(self.forme_overlay());
        let region = self.world_viewport();
        let (link_cmds, tier_cmds) = if tiered {
            let links = self.tier_link_cmds(region, &shown);
            (links, self.tier_render_pass(w, h, &shown))
        } else {
            (self.link_cmds(region, &shown), Vec::new())
        };
        underlay.splice_world_overlays(link_cmds);
        underlay.splice_world_overlays(self.fold_overlay(&folds, |key| self.world_position_of(key)));
        if self.show_community_rings
            && let Some(community) = self.channels.community_held()
        {
            let rings = community_ring_overlay(&self.view, community, |k| self.node_size(k) / 2.0);
            underlay.splice_world_overlays(rings);
        }
        if self.show_bridge_rings
            && let Some(bridges) = self.channels.bridges_held(self.bridge_metric)
        {
            let rings = bridge_ring_overlay(&self.view, bridges, |k| self.node_size(k) / 2.0);
            underlay.splice_world_overlays(rings);
        }

        observer.mark(2);
        let badges: Vec<((f32, f32), String)> = if self.render_gnodes_as_dom {
            Vec::new()
        } else {
            folds
                .iter()
                .filter_map(|fold| {
                    let at = self.fold_badge_anchor(fold, |key| self.world_position_of(key))?;
                    Some((at, fold.badge()))
                })
                .collect()
        };
        let stage_node = self.stage_node;
        let stage_style = self.stage_style.as_str();
        let mut badge_nodes = std::mem::take(&mut self.fold_badge_nodes);
        let caption_scale = labels::caption_scale(self.camera.zoom, self.caption_min_px);
        let caption_styles = if (caption_scale - self.caption_scale).abs() > f32::EPSILON {
            self.caption_scale = caption_scale;
            self.caption_nodes()
        } else {
            Vec::new()
        };
        let caption_style = labels::caption_style(caption_scale);
        observer.mark(3);
        let (_, restyle) = self.node_document.mutate_dom(|dom| {
            set_style(dom, stage_node, stage_style);
            for gnode in &updates.hidden {
                hide_box(dom, *gnode);
            }
            for (gnode, style, class) in &updates.shown {
                set_style(dom, *gnode, style);
                set_class(dom, *gnode, class);
            }
            for (caption, label) in &updates.captions {
                labels::set_caption(dom, *caption, label);
            }
            for caption in &caption_styles {
                set_style(dom, *caption, &caption_style);
            }
            place_fold_badges(dom, stage_node, &mut badge_nodes, &badges);
        });
        self.fold_badge_nodes = badge_nodes;
        tracing::debug!(?restyle, "canvas pool: Livery mutation batch");
        observer.mark(4);
        let nodes_plist = self
            .node_document
            .frame(w, h)
            .expect("canvas Livery/Buckram node frame");
        observer.mark(5);

        // Directly painted cards share one image table and one depth-ordered
        // command stream. The pooled document still supplies seated bodies.
        use crate::canvas::node_looks::marks;
        let (mut direct, mut direct_images) = (Vec::new(), Vec::new());
        let (mut over, mut over_images) = (Vec::new(), Vec::new());
        if !self.render_gnodes_as_dom {
            let order = &bodies;
            // The pooled document is still a single layer. Cards nearer
            // than its frontmost seat must cover that seat's face and pin.
            let front = order.iter().rposition(|body| body.has(marks::SEATED));
            for (index, item) in order.iter().enumerate() {
                let seated = item.has(marks::SEATED);
                let above = tiered || seated || front.is_some_and(|last| index > last);
                if seated || tiered {
                    Self::append_stem(item, &mut direct);
                }
                let (commands, images) = if above {
                    (&mut over, &mut over_images)
                } else {
                    (&mut direct, &mut direct_images)
                };
                if !tiered && !seated {
                    Self::append_stem(item, commands);
                    self.append_body(item, commands);
                }
                self.append_face(item, commands, images);
                if item.has(marks::KEPT) {
                    commands.extend(self.pin_mark_cmds(std::slice::from_ref(item)));
                }
            }
        }
        observer.mark(6);

        let route_cmds = self.route_cmds(&folds, &bodies);

        let marquee_cmds = self
            .marquee
            .map(|origin| marquee_rect_cmds(origin, self.cursor));
        let bg_cmds = background_cmds(w, h, self.backdrop);
        let (wash_cmds, wash_pending) =
            self.content_backdrop_commands(presentation_dt, shown.scope, shown.folded);
        let territory_cmds = self.territory_commands();
        let projection_backdrop_cmds = self.projection_backdrop_commands();
        let strategy_region_cmds = self.strategy_region_commands();
        let ambient_cmds: Vec<PaintCmd> = self
            .ambient
            .as_ref()
            .map(|sim| sim.paint(w as f32, h as f32, self.ambient_tincture))
            .unwrap_or_default();
        let (scene_cmds, scene_sprite_cmds, scene_sprite_images) = self.scene_body_layers();

        let fluid_cmds = self.fluid_cmds();
        observer.mark(7);

        let viewport_bounds =
            LayoutRect::new(LayoutPoint::zero(), LayoutPoint::new(w as f32, h as f32));
        let underlay_commands =
            super::super::cull::visible_commands(underlay.commands(), viewport_bounds);
        let node_commands =
            super::super::cull::visible_commands(nodes_plist.commands(), viewport_bounds);
        observer.mark(8);
        let mut layers = vec![CompositeLayer::commands_only(&bg_cmds)];
        if !wash_cmds.is_empty() {
            layers.push(CompositeLayer::commands_only(&wash_cmds));
        }
        if !territory_cmds.is_empty() {
            layers.push(CompositeLayer::commands_only(&territory_cmds));
        }
        if !projection_backdrop_cmds.is_empty() {
            layers.push(CompositeLayer::commands_only(&projection_backdrop_cmds));
        }
        if !strategy_region_cmds.is_empty() {
            layers.push(CompositeLayer::commands_only(&strategy_region_cmds));
        }
        if !ambient_cmds.is_empty() {
            layers.push(CompositeLayer::commands_only(&ambient_cmds));
        }
        if !scene_cmds.is_empty() {
            layers.push(CompositeLayer::commands_only(&scene_cmds));
        }
        if !scene_sprite_cmds.is_empty() {
            layers.push(CompositeLayer {
                commands: &scene_sprite_cmds,
                fonts: &[],
                images: &scene_sprite_images,
            });
        }
        if !fluid_cmds.is_empty() {
            layers.push(CompositeLayer::commands_only(&fluid_cmds));
        }
        layers.push(CompositeLayer::commands_only(&underlay_commands));
        if !route_cmds.is_empty() {
            layers.push(CompositeLayer::commands_only(&route_cmds));
        }
        if !tier_cmds.is_empty() {
            layers.push(CompositeLayer::commands_only(&tier_cmds));
        }
        if !self.render_gnodes_as_dom {
            if !direct.is_empty() {
                layers.push(CompositeLayer {
                    commands: &direct, fonts: &[], images: &direct_images,
                });
            }
            layers.push(CompositeLayer {
                commands: &node_commands,
                fonts: nodes_plist.fonts(),
                images: nodes_plist.images(),
            });
            if !over.is_empty() {
                layers.push(CompositeLayer {
                    commands: &over, fonts: &[], images: &over_images,
                });
            }
        }
        if let Some(cmds) = marquee_cmds.as_ref() {
            layers.push(CompositeLayer::commands_only(cmds));
        }
        let scene = finish(viewport, &layers);

        let after_cull = layers
            .iter()
            .map(|layer| layer.commands.len())
            .sum::<usize>();
        let culled = underlay.commands().len() - underlay_commands.len()
            + if self.render_gnodes_as_dom {
                0
            } else {
                nodes_plist.commands().len() - node_commands.len()
            };
        observer.counts(
            self.graph.node_count(),
            bodies.len(),
            after_cull + culled,
            after_cull,
        );

        let needs_redraw = settling || returning
            || gliding
            || dragging
            || following
            || self.ambient.is_some()
            || self.meaning_pending()
            || wash_pending;
        self.body_scratch = bodies;
        observer.mark(9);
        (scene, needs_redraw)
    }
}

impl Canvas {
    fn coupling_overlay(&self, bodies: &[ScreenBody]) -> Vec<PaintCmd> {
        if self.graph.couplings().next().is_none() {
            return Vec::new();
        }
        let projection = crate::Projection {
            nodes: bodies
                .iter()
                .map(|item| crate::projection::PositionedNode {
                    node: self.map_scene.page(item.instance).expect("mounted page"),
                    position: item.at,
                    radius: item.look.side * 0.5,
                })
                .collect(),
            ..crate::Projection::empty()
        };
        visual_overlays(&self.graph, &projection, &self.style)
    }
}
