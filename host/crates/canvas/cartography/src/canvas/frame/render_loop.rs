use std::sync::Arc;
use std::time::Duration;

use super::super::elapsed::FrameElapsed;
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

        self.sync_node_document_mode();
        let tiered = self.gpu_node_tier_active();
        self.apply_forme_region();
        self.sync_attention();
        self.tend_link_suggestions();
        let settling = if let Some(elapsed) = elapsed {
            let report = self
                .physics
                .advance_elapsed(&mut self.view, elapsed.physics, elapsed.config);
            self.elapsed_step = Some(report);
            report.settling
        } else {
            self.physics.advance_frame(&mut self.view)
        };
        observer.mark(0);
        if let Some(sim) = self.ambient.as_mut() {
            sim.advance(1.0 / 60.0);
        }
        self.apply_strategy_to_view();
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
        self.refresh_weighted_edges();
        let dragging = self.drag.is_some_and(|d| d.moved);
        if let Some(d) = self.drag {
            if d.moved {
                self.view
                    .set_position(d.node, self.screen_to_world(self.cursor));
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

        let mut positions: HashMap<NodeKey, PortablePoint> = if tiered {
            HashMap::new()
        } else {
            self.view
                .positions()
                .map(|(k, p)| (k, PortablePoint::new(p.x, p.y)))
                .collect()
        };
        let mut on_screen: HashSet<NodeKey> = self
            .view
            .cull_aabb(self.world_viewport())
            .into_iter()
            .collect();
        let scoped: Option<HashSet<NodeKey>> =
            self.scope.as_ref().map(|s| s.iter().copied().collect());
        let folds = self.fold_projections();
        let folded_members: HashSet<NodeKey> =
            folds.iter().flat_map(FoldProjection::hidden).collect();
        let fold_members: HashSet<_> = folds
            .iter()
            .flat_map(|fold| fold.members.iter().copied())
            .collect();
        let node_visible = |key: NodeKey| {
            scoped.as_ref().is_none_or(|scope| scope.contains(&key))
                && !folded_members.contains(&key)
        };
        on_screen.retain(|key| node_visible(*key));
        let visible_keys: Vec<NodeKey> = if tiered {
            Vec::new()
        } else {
            self.graph
                .nodes()
                .map(|(key, _)| key)
                .filter(|key| node_visible(*key))
                .collect()
        };
        let tier_choice = tiered.then(|| self.tier_choose(&on_screen, w, h));
        let chosen_set: Option<HashSet<NodeKey>> = tier_choice
            .as_ref()
            .map(|choice| choice.chosen.iter().copied().collect());
        if let Some(chosen) = &chosen_set {
            for key in chosen.iter().chain(fold_members.iter()) {
                if let Some(p) = self.view.position_of(*key) {
                    positions.insert(*key, PortablePoint::new(p.x, p.y));
                }
            }
        }

        let grammar = self.grammar_frame();

        let arrangement = (!tiered).then(|| match (&self.scope, folds.is_empty()) {
            (None, true) => self.cached_identity_arrangement(),
            _ => Arc::new(crate::canvas::underlay::arrangement_of_keys(
                &self.graph,
                &visible_keys,
            )),
        });
        observer.mark(1);
        let mut underlay = match &arrangement {
            None => canvas_paint_list_empty(viewport, self.camera, &self.style, self.generation),
            Some(arrangement) => canvas_paint_list_demoted_from_arrangement(
                &self.graph,
                arrangement,
                |k| positions.get(&k).copied(),
                |k| !on_screen.contains(&k),
                |_| false,
                |k| Some(self.node_size(k) / 2.0),
                viewport,
                self.camera,
                &self.style,
                self.generation,
            ),
        };
        underlay.splice_world_underlay(field_overlay(
            &self.graph,
            self.active_field(),
            self.hidden_field_ids(),
        ));
        underlay.splice_world_underlay(self.forme_overlay());
        if !tiered {
            underlay.splice_world_overlays(link_overlay_from_segments(
                self.rendered_link_segments(),
                &self.selected_links,
                |key| node_visible(key) && !fold_members.contains(&key),
                |from, to| super::super::grammar_view::link_tone(grammar.as_ref(), from, to),
            ));
        }
        underlay.splice_world_overlays(self.fold_overlay(&folds, &positions));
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
        let mut gnode_updates: Vec<(DomNodeId, String, Option<String>)> = Vec::new();
        let mut caption_updates: Vec<(DomNodeId, String)> = Vec::new();
        let mut tier_cmds: Vec<PaintCmd> = Vec::new();
        if let (Some(choice), Some(chosen)) = (&tier_choice, &chosen_set) {
            tier_cmds = self.tier_render_pass(w, h, chosen, choice.hovered, &node_visible);
            self.tier_seat(&choice.chosen);
            let held: HashSet<usize> = self.node_tier.assigner.holders().map(|(_, s)| s).collect();
            for (slot, element) in self.node_tier.dom.iter_mut().enumerate() {
                if !held.contains(&slot) && !element.hidden {
                    gnode_updates.push((element.gnode, HIDDEN.to_string(), None));
                    element.hidden = true;
                }
            }
            let labelled =
                self.labelled_nodes(&choice.chosen, |key| positions.get(&key).copied(), &grammar, (w, h));
            for &key in &choice.chosen {
                let Some(slot) = self.node_tier.assigner.slot(key) else { continue };
                let pos = positions.get(&key).copied().unwrap_or_default();
                let element = &self.node_tier.dom[slot];
                let Some((style, mut class)) = self.gnode_presentation(key, pos, &grammar) else {
                    if !element.hidden {
                        gnode_updates.push((element.gnode, HIDDEN.to_string(), None));
                        self.node_tier.dom[slot].hidden = true;
                    }
                    continue;
                };
                if !labelled.contains(&key) {
                    class.push_str(labels::UNLABELLED);
                }
                gnode_updates.push((element.gnode, style, Some(class)));
                let label = labels::caption_text(&self.graph.node_display_label(key));
                let element = &mut self.node_tier.dom[slot];
                element.hidden = false;
                if element.label != label {
                    caption_updates.push((element.caption, label.clone()));
                    element.label = label;
                }
            }
        } else {
            let gnodes: Vec<(NodeKey, DomNodeId)> = if self.render_gnodes_as_dom {
                Vec::new()
            } else {
                self.gnode_of.iter().map(|(&k, &g)| (k, g)).collect()
            };
            gnode_updates.reserve(gnodes.len());
            let shown: Vec<NodeKey> = gnodes
                .iter()
                .map(|(key, _)| *key)
                .filter(|key| node_visible(*key) && on_screen.contains(key))
                .collect();
            let labelled =
                self.labelled_nodes(&shown, |key| positions.get(&key).copied(), &grammar, (w, h));
            for (key, gnode) in gnodes {
                if !node_visible(key) {
                    gnode_updates.push((gnode, HIDDEN.to_string(), None));
                    continue;
                }
                let pos = positions.get(&key).copied().unwrap_or_default();
                match self.gnode_presentation(key, pos, &grammar) {
                    Some((style, mut class)) => {
                        if !labelled.contains(&key) {
                            class.push_str(labels::UNLABELLED);
                        }
                        gnode_updates.push((gnode, style, Some(class)));
                    },
                    None => gnode_updates.push((gnode, HIDDEN.to_string(), None)),
                }
            }
        }
        let badges: Vec<((f32, f32), String)> = if self.render_gnodes_as_dom {
            Vec::new()
        } else {
            folds
                .iter()
                .filter_map(|fold| {
                    let at = self.fold_badge_anchor(fold, |key| positions.get(&key).copied())?;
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
            for (gnode, style, class) in &gnode_updates {
                if style == HIDDEN {
                    hide_box(dom, *gnode);
                    continue;
                }
                set_style(dom, *gnode, style);
                if let Some(class) = class {
                    set_class(dom, *gnode, class);
                }
            }
            for (caption, label) in &caption_updates {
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

        let dom_keys = chosen_set.as_ref().unwrap_or(&on_screen);
        let (face_cmds, face_images) = self.face_layer(dom_keys, &positions);
        observer.mark(6);

        let stem_cmds = self.height_stem_cmds(dom_keys, &positions);
        let pin_cmds = self.pin_mark_cmds(&on_screen, &positions);

        let marquee_cmds = self
            .marquee
            .map(|origin| marquee_rect_cmds(origin, self.cursor));
        let bg_cmds = background_cmds(w, h, self.backdrop);
        let (wash_cmds, wash_pending) =
            self.content_backdrop_commands(presentation_dt, scoped, folded_members);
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
        if !tier_cmds.is_empty() {
            layers.push(CompositeLayer::commands_only(&tier_cmds));
        }
        if !self.render_gnodes_as_dom {
            if !stem_cmds.is_empty() {
                layers.push(CompositeLayer::commands_only(&stem_cmds));
            }
            layers.push(CompositeLayer {
                commands: &node_commands,
                fonts: nodes_plist.fonts(),
                images: nodes_plist.images(),
            });
            if !face_cmds.is_empty() {
                layers.push(CompositeLayer {
                    commands: &face_cmds,
                    fonts: &[],
                    images: &face_images,
                });
            }
            if !pin_cmds.is_empty() {
                layers.push(CompositeLayer::commands_only(&pin_cmds));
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
            on_screen.len(),
            after_cull + culled,
            after_cull,
        );

        let needs_redraw = settling
            || gliding
            || dragging
            || following
            || self.ambient.is_some()
            || self.meaning_pending()
            || wash_pending;
        observer.mark(9);
        (scene, needs_redraw)
    }
}

impl Canvas {
    fn cached_identity_arrangement(&mut self) -> Arc<incipit::forme::Arrangement> {
        let key = (self.graph.structural_input_key(), self.graph.node_count());
        if let Some((held, arrangement)) = &self.identity_arrangement
            && *held == key
        {
            return Arc::clone(arrangement);
        }
        let arrangement = Arc::new(identity_arrangement(&self.graph));
        self.identity_arrangement = Some((key, Arc::clone(&arrangement)));
        arrangement
    }
}
