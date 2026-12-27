use euclid::default::Box2D;
use genet_scripted_dom::{NodeId as DomNodeId, ScriptedDom};
use kernel::graph::NodeKey;
use paint_list_api::PaintCmd;
use scenograph::link::LinkStratum;

use super::data::{self, Changed, NodeRow, RowsKey, ShownPages, flags, link, shape};
use super::{NodeTier, pool};
use crate::canvas::edge_cells::{
    link_halos, link_overlay_from_segments, link_width, stratum_color,
};
use crate::canvas::node_looks::marks;
use crate::canvas::{Canvas, NodeShape};

#[cfg(feature = "gpu-nodes")]
impl Canvas {
    pub fn set_gpu_node_device(&mut self, device: Option<super::GpuNodeDevice>) {
        self.node_tier.gpu = device.map(super::gpu::GpuNodes::new);
        self.node_tier.cpu.everything_changed();
    }

    pub fn gpu_node_target(&self) -> Option<super::GpuNodeTarget> {
        if !self.gpu_node_tier_active() {
            return None;
        }
        self.node_tier.gpu.as_ref()?.target()
    }
}

impl NodeTier {
    fn wanted_elements(&self, pages: usize) -> usize {
        self.max_dom.min(pages).max(1)
    }

    pub(crate) fn build_pool(&mut self, pages: usize) -> (ScriptedDom, DomNodeId) {
        let count = self.wanted_elements(pages);
        let (mut dom, stage) = pool::build_stage();
        self.dom = pool::add_elements(&mut dom, stage, None, "", count);
        self.assigner = super::SlotAssigner::default();
        self.assigner.grow(count);
        (dom, stage)
    }
}

impl Canvas {
    pub(crate) fn update_node_document(&mut self) {
        let Self {
            node_document,
            node_tier,
            map_scene,
            stage_node,
            fold_badge_nodes,
            caption_scale,
            ..
        } = self;
        node_tier
            .assigner
            .release(|id| map_scene.page(id).is_none());
        let want = node_tier.wanted_elements(map_scene.item_count());
        let held = node_tier.dom.len();
        if want <= held {
            return;
        }
        let style = crate::canvas::frame::labels::caption_style(*caption_scale);
        let before = fold_badge_nodes.first().map(|badge| badge.0);
        node_document.mutate_dom(|dom| {
            node_tier.dom.extend(pool::add_elements(
                dom,
                *stage_node,
                before,
                &style,
                want - held,
            ));
        });
        node_tier.assigner.grow(want);
    }

    #[cfg(test)]
    pub(crate) fn rebuild_node_document(&mut self) {
        let (dom, stage) = self.node_tier.build_pool(self.graph.node_count());
        self.node_document = genet_livery::LiveryDocument::new(
            dom,
            genet_livery::StyleSet::cambium(&crate::canvas::build::NODE_SHEET),
            genet_livery::Device::screen(1.0, 1.0),
        );
        self.stage_node = stage;
        self.fold_badge_nodes.clear();
        self.caption_scale = 1.0;
        self.apply_node_font();
    }

    pub(crate) fn seated_node(&self, id: sceno::InstanceId) -> Option<DomNodeId> {
        let slot = self.node_tier.assigner.seat(id)?;
        Some(self.node_tier.dom[slot].gnode)
    }

    #[cfg(test)]
    pub(crate) fn page_element(&self, key: NodeKey) -> Option<DomNodeId> {
        self.seated_node(self.map_scene.primary(key)?)
    }

    pub(crate) fn tier_seat(&mut self, chosen: &[sceno::InstanceId]) {
        self.node_tier.assigner.assign(chosen);
        for &id in chosen {
            if let Some(key) = self.map_scene.page(id) {
                self.looks.mark(key, marks::SEATED);
            }
        }
        self.node_tier.stats.dom_nodes = self.node_tier.assigner.len();
    }

    pub(crate) fn link_cmds(&self, region: Box2D<f32>, shown: &ShownPages) -> Vec<PaintCmd> {
        link_overlay_from_segments(
            &self.placed_link_segments(region),
            &self.selected_links,
            |key| shown.links_of(key),
            |from, to| self.link_tone(from, to),
            self.camera.zoom,
        )
    }

    pub(crate) fn tier_link_cmds(
        &mut self,
        region: Box2D<f32>,
        shown: &ShownPages,
    ) -> Vec<PaintCmd> {
        let mut cpu = std::mem::take(&mut self.node_tier.cpu);
        self.tier_fill_links(&mut cpu);
        self.node_tier.cpu = cpu;
        if self.links_respond() {
            return self.link_cmds(region, shown);
        }
        let segments = self.place_held_links(&self.node_tier.cpu.painted_links, region);
        let (own, straight): (Vec<_>, Vec<_>) =
            segments.into_iter().partition(|link| link.is_self_link());
        let shows = |key| shown.links_of(key);
        let mut cmds = link_halos(&straight, &self.selected_links, shows);
        cmds.extend(link_overlay_from_segments(
            &own,
            &self.selected_links,
            shows,
            |from, to| self.link_tone(from, to),
            self.camera.zoom,
        ));
        cmds
    }

    fn tier_fill_links(&self, cpu: &mut data::NodeCpuData) {
        let held = (!self.links_respond()).then(|| self.held_links());
        let revision = held.as_ref().map(|held| held.revision);
        if cpu.held_links == Some(revision) && cpu.selected_links == self.selected_links {
            return;
        }
        cpu.links.clear();
        cpu.arrows.clear();
        cpu.painted_links.clear();
        for held in held.iter().flat_map(|held| held.iter()) {
            let look = &held.appearance;
            let selected = self.selected_links.contains(&look.key);
            if selected || held.from == held.to {
                cpu.painted_links.push(held.clone());
            }
            if held.from == held.to {
                continue;
            }
            let row = (cpu.links.len() / 4) as u32;
            let mut bits = 0;
            if held.paired {
                bits |= match look.key.stratum {
                    LinkStratum::Surface => link::BEFORE,
                    LinkStratum::Resource => link::AFTER,
                };
            }
            if selected {
                bits |= link::SELECTED;
            }
            let color = stratum_color(look);
            let rgba = [color.r, color.g, color.b, color.a]
                .map(|part| (part * 255.0).round() as u8);
            cpu.links.extend(data::pack_link(
                held.from.index() as u32,
                held.to.index() as u32,
                rgba,
                link_width(look.strength),
                bits,
            ));
            for (on, kind) in [
                (look.marks.forward, link::FORWARD),
                (look.marks.reverse, link::REVERSE),
                (look.marks.opposed, link::OPPOSED),
            ] {
                if on {
                    cpu.arrows.push(row << 2 | kind);
                }
            }
        }
        cpu.held_links = Some(revision);
        cpu.selected_links.clone_from(&self.selected_links);
        cpu.links_changed = true;
    }

    fn tier_row(&self, index: usize, shown: &ShownPages) -> [u32; 4] {
        let key = NodeKey::new(index);
        let (Some(look), Some(_)) = (self.looks.look(key), self.places.get(key)) else {
            return [0; 4];
        };
        if !shown.page(key) {
            return [0; 4];
        }
        let marked = self.looks.marks_at(index);
        let solid = look.solid(self.graph_grammar, marks::attention(marked));
        let half = solid.side * 0.5;
        if !(half.is_finite() && half > 0.0 && solid.height.is_finite()) {
            return [0; 4];
        }
        let ink = self.body_ink(look, marked);
        let shape = match solid.shape {
            NodeShape::Diamond => shape::DIAMOND,
            NodeShape::Hexagon => shape::HEXAGON,
            _ => shape::ROUNDED,
        };
        let boxed = shape == shape::ROUNDED;
        let mut bits = flags::VISIBLE;
        for (on, bit) in [
            (marked & (marks::SEATED | marks::DIRECT) == 0, flags::BODY),
            (shown.links_of(key), flags::LINKED),
            (marked & marks::LOUD != 0, flags::LOUD),
            (ink.fill.is_none(), flags::HOLLOW),
            (boxed && ink.underline, flags::UNDERLINE),
        ] {
            if on {
                bits |= bit;
            }
        }
        NodeRow {
            half,
            lift: solid.height,
            rgb: ink.fill.unwrap_or_default(),
            opacity: ink.opacity,
            shape,
            radius_fraction: solid.corner_radius / half,
            ring: if boxed { ink.ring_out } else { 0.0 },
            flags: bits,
        }
        .words()
    }

    pub(crate) fn tier_fill(&mut self, shown: &ShownPages) {
        let mut cpu = std::mem::take(&mut self.node_tier.cpu);
        let moved = cpu.places != Some(self.places.revision());
        if moved {
            cpu.positions.clear();
            cpu.positions
                .extend(self.places.rows().iter().flat_map(|point| {
                    let shown = |value: f32| if value.is_finite() { value } else { 0.0 };
                    [shown(point.x).to_bits(), shown(point.y).to_bits(), 0, 0]
                }));
            cpu.places = Some(self.places.revision());
            cpu.positions_changed = true;
        }
        let same_rows = cpu.rows_key.as_ref().is_some_and(|key| {
            key.builds == self.looks.builds()
                && key.mark == self.grammar.suggestions.mark
                && key.ink == self.caption_ink()
                && key.categories == self.category_colors
                && key.shown == *shown
        });
        if same_rows {
            cpu.resize_rows(self.looks.len());
            let mut rows = std::mem::take(&mut cpu.patched);
            rows.extend_from_slice(&self.looks.edited()[cpu.edits_read..]);
            rows.extend_from_slice(self.looks.marked());
            for row in rows {
                cpu.set_row(row, self.tier_row(row as usize, shown));
            }
        } else {
            cpu.attrs.clear();
            cpu.attrs
                .extend((0..self.looks.len()).flat_map(|index| self.tier_row(index, shown)));
            cpu.attrs_changed = Changed::All;
            cpu.rows_key = Some(RowsKey {
                builds: self.looks.builds(),
                mark: self.grammar.suggestions.mark,
                ink: self.caption_ink(),
                categories: self.category_colors.clone(),
                shown: shown.clone(),
            });
        }
        cpu.edits_read = self.looks.edited().len();
        cpu.patched.clear();
        cpu.patched.extend_from_slice(self.looks.marked());
        let view = self.map_scene.view();
        let order = view.items().filter_map(|item| {
            let page = self.map_scene.page(item.instance)?;
            Some(page.index() as u32)
        });
        cpu.set_order(order);
        self.node_tier.stats.nodes = cpu.order.len();
        self.node_tier.stats.links = cpu.links.len() / 4;
        self.node_tier.cpu = cpu;
    }

    pub(crate) fn tier_render_pass(
        &mut self,
        w: u32,
        h: u32,
        shown: &ShownPages,
    ) -> Vec<PaintCmd> {
        #[cfg(feature = "gpu-nodes")]
        let started = std::time::Instant::now();
        self.tier_fill(shown);
        #[cfg(feature = "gpu-nodes")]
        {
            let quiet = if self.graph_grammar {
                crate::canvas::grammar_view::LINK_QUIET
            } else {
                1.0
            };
            let (camera, caption) = (self.camera, self.caption_ink());
            let tier = &mut self.node_tier;
            let Some(gpu) = tier.gpu.as_mut() else {
                return Vec::new();
            };
            let report = gpu.render(super::gpu::PassInput {
                viewport: (w as f32, h as f32),
                pixel_scale: tier.pixel_scale,
                camera,
                quiet,
                caption,
                cpu: &mut tier.cpu,
                key: tier.producer_key,
            });
            tier.stats.rendered = report.rendered;
            tier.stats.uploaded_bytes = report.uploaded_bytes;
            tier.stats.cpu_ms = started.elapsed().as_secs_f64() * 1e3;
            let Some(target) = gpu.target() else {
                return Vec::new();
            };
            use paint_list_api::{CommonPlacement, ExternalTextureItem, LayoutPoint, LayoutRect};
            let bounds = LayoutRect::new(LayoutPoint::zero(), LayoutPoint::new(w as f32, h as f32));
            return vec![PaintCmd::DrawExternalTexture(ExternalTextureItem {
                placement: CommonPlacement::new(bounds),
                texture_key: target.key,
                opacity: 1.0,
                content_generation: Some(target.generation),
            })];
        }
        #[cfg(not(feature = "gpu-nodes"))]
        {
            let _ = (w, h);
            Vec::new()
        }
    }
}
