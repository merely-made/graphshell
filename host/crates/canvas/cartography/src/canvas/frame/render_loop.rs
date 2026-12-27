use std::time::Duration;

use super::super::coupling_paint::visual_overlays;
use super::super::elapsed::FrameElapsed;
use super::super::node_tier::ShownPages;
use super::*;

#[path = "render_loop/straight.rs"]
mod straight;
use straight::Straight;

impl Canvas {
    pub(in super::super) fn frame_observed(
        &mut self,
        w: u32,
        h: u32,
        elapsed: Option<FrameElapsed>,
        observer: &mut impl super::super::frame_profile::Observer,
    ) -> (Scene, bool) {
        let (result, moving) = self.frame_layers(
            w, h, elapsed, observer, true, straight::compose,
        );
        match result {
            Ok(scene) => { self.last_translation_error = None; (scene, moving) }
            Err(error) => { self.last_translation_error = Some(error); (Scene::new(w.max(1),h.max(1)), moving) }
        }
    }

    pub fn embedded_graph_paint(&mut self, w: u32, h: u32) -> Vec<PaintCmd> {
        self.reset_frame_time();
        self.frame_layers(w, h, None, &mut super::super::frame_profile::Unprofiled, false, |_, layers, _| {
            layers.iter().flat_map(|layer| layer.commands.iter())
                .filter(|cmd| !matches!(cmd, PaintCmd::DrawText(_)))
                .cloned().collect()
        }).0
    }

    fn frame_layers<R>(&mut self, w: u32, h: u32, elapsed: Option<FrameElapsed>,
        observer: &mut impl super::super::frame_profile::Observer,
        direct_scene: bool,
        finish: impl FnOnce(DeviceIntSize, &[CompositeLayer<'_>], Vec<Straight>) -> R,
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
        let mut straight = Vec::new();
        if tiered {
            underlay.splice_world_overlays(self.tier_link_cmds(region, &shown));
        } else if direct_scene && underlay.commands().len() == 2
            && let Some(rows) = self.straight_links(region, &shown)
        {
            straight = rows;
        } else {
            underlay.splice_world_overlays(self.link_cmds(region, &shown));
        }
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

        let viewport_bounds =
            LayoutRect::new(LayoutPoint::zero(), LayoutPoint::new(w as f32, h as f32));
        let node_commands =
            super::super::cull::visible_commands(nodes_plist.commands(), viewport_bounds);
        let stack = self.item_stack(&mut bodies, &node_commands, badges.len(), tiered);
        let tier_cmds = if tiered {
            self.tier_render_pass(w, h, &shown)
        } else {
            Vec::new()
        };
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
        // A rich background can contribute arbitrary transforms and paint
        // before the link layer. Let the regular compositor place those.
        if !straight.is_empty() && layers.len() != 1 {
            underlay.splice_world_underlay(straight.drain(..).filter_map(Straight::paint));
        }
        let underlay_commands =
            super::super::cull::visible_commands(underlay.commands(), viewport_bounds);
        observer.mark(8);
        layers.push(CompositeLayer::commands_only(&underlay_commands));
        if !route_cmds.is_empty() {
            layers.push(CompositeLayer::commands_only(&route_cmds));
        }
        if !tier_cmds.is_empty() {
            layers.push(CompositeLayer::commands_only(&tier_cmds));
        }
        stack.layers(&node_commands, &nodes_plist, &mut layers);
        if let Some(cmds) = marquee_cmds.as_ref() {
            layers.push(CompositeLayer::commands_only(cmds));
        }
        let direct = straight.len();
        let scene = finish(viewport, &layers, straight);

        let after_cull = direct + layers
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
