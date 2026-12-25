use super::*;

impl Canvas {
    pub fn new() -> Self {
        Self::from_graph(Graph::new())
    }

    pub fn with_sample_graph() -> Self {
        Self::from_graph(sample_graph())
    }

    pub fn with_graph(graph: Graph) -> Self {
        Self::with_graph_on(graph, None)
    }

    pub fn with_graph_remote(graph: Graph, transport: Box<dyn seiche::Transport>) -> Self {
        Self::with_graph_on(graph, Some(transport))
    }

    fn with_graph_on(graph: Graph, transport: Option<Box<dyn seiche::Transport>>) -> Self {
        let mut canvas = Self::from_graph_on(graph, transport);
        let positions: Vec<(NodeKey, Point2D<f32>)> = canvas
            .graph
            .nodes()
            .map(|(key, _node)| (key, Point2D::zero()))
            .collect();
        for &(key, pos) in &positions {
            canvas.view.set_position(key, pos);
        }
        canvas.physics.seed(positions);
        canvas.physics.halt();
        canvas
    }

    pub fn set_graph(&mut self, graph: Graph) {
        let scope_members: Option<Vec<_>> = self.scope.as_ref().map(|scope| {
            scope
                .iter()
                .filter_map(|key| self.graph.get_node(*key).map(|node| node.id))
                .collect()
        });
        let retired = std::mem::take(&mut self.cache_memberships);
        self.retire_member_caches(&retired);
        self.physics
            .sync_nodes_retiring(Vec::new(), retired.keys().copied().collect());
        for key in self.forme_held.drain() {
            self.physics.unpin(key);
        }
        self.graph = graph;
        self.reconciled = None;
        self.sizes_sent = false;
        self.laws_built_from = None;
        self.wash = Default::default();
        self.described_keys = Default::default();
        if let Some(roster) = self.exact_scope.clone() {
            self.scope = Some(self.resolve_exact_scope(&roster));
        } else if let Some(members) = scope_members {
            let keys = members
                .into_iter()
                .filter_map(|id| self.graph.get_node_key_by_id(id));
            self.scope = Some(crate::canvas::view::in_order(keys));
        }
        self.forget_graph_models();
        self.last_strategy_inputs = None;
        *self
            .strategy_graph_memo
            .get_mut()
            .expect("strategy input cache") = None;
        self.forme_region = None;
        self.forme_guides = None;
        self.forme_held.clear();
        self.selected.clear();
        self.selected_links.clear();
        self.selected_link_appearances.clear();
        self.hidden_edges.clear();
        self.hidden_links.clear();
        self.hidden_assertions.clear();
        self.link_path_response = Default::default();
        self.active_field = None;
        self.hidden_fields.clear();
        self.node_states.clear();
        self.node_shapes.clear();
        self.node_faces.clear();
        self.derived_face_cache.clear();
        self.node_sizes.clear();
        self.node_sprites.clear();
        self.node_sprite_hulls.clear();
        self.node_materials.clear();
        self.pending_image_requests.clear();
        self.requested_images.clear();
        self.projection_score = None;
        self.projection_representations.clear();
        self.projection_marks.clear();
        self.node_rule_representations.clear();
        self.node_rule_marks.clear();
        self.graph_view_epoch = self
            .graph_view_epoch
            .checked_add(1)
            .expect("Canvas epoch exhausted");
        self.restored_score_hold = None;
        self.strategy_positions = None;
        self.paused_positions = None;
        self.channels = crate::signals::ChannelRegistry::new();
        self.drag = None;
        self.pinned_nodes.clear();
        let suggestions = std::mem::take(&mut self.grammar.suggestions);
        let links = std::mem::take(&mut self.grammar.links);
        self.grammar = Default::default();
        self.grammar.suggestions = suggestions;
        self.grammar.links = links;
        self.strategy_regions.clear();
        self.mosaic = Default::default();
        self.field_drag = None;
        self.marquee = None;
        self.middle_drag = None;
        self.folds.clear();
        self.fold_press = None;
        self.fold_undo.clear();
        self.fold_redo.clear();
        self.reconcile_derived();
        self.sync_arrangement_roles();
        let positions: Vec<(NodeKey, Point2D<f32>)> = self
            .graph
            .nodes()
            .map(|(key, _node)| (key, Point2D::zero()))
            .collect();
        for &(key, pos) in &positions {
            self.view.set_position(key, pos);
        }
        self.reset_frame_time();
        self.physics.reset_field_runtime(positions);
        self.reset_frame_time();
        self.physics.halt();
        self.generation += 1;
    }

    pub(crate) fn from_graph(graph: Graph) -> Self {
        Self::from_graph_on(graph, None)
    }

    fn from_graph_on(graph: Graph, transport: Option<Box<dyn seiche::Transport>>) -> Self {
        let (physics, view) = match transport {
            #[cfg(feature = "physics-engine")]
            None => {
                let sim = build_simulation(&graph);
                let view = sim.view();
                (Physics::inline(sim, SETTLE_TICKS), view)
            },
            #[cfg(not(feature = "physics-engine"))]
            None => crate::canvas::seiche_bridge::remote_physics(
                &graph,
                Box::new(crate::canvas::seiche_bridge::UnavailableTransport::default()),
                SETTLE_TICKS,
            ),
            Some(transport) => {
                crate::canvas::seiche_bridge::remote_physics(&graph, transport, SETTLE_TICKS)
            },
        };
        let mut node_tier = super::super::node_tier::NodeTier::new();
        let (node_dom, stage_node) = node_tier.build_pool(graph.node_count());
        let node_document = genet_livery::LiveryDocument::new(
            node_dom,
            genet_livery::StyleSet::cambium(&crate::canvas::build::NODE_SHEET),
            genet_livery::Device::screen(1.0, 1.0),
        );
        let mut canvas = Self {
            graph,
            described_keys: Default::default(),
            cache_memberships: Default::default(),
            reconciled: None,
            sizes_sent: false,
            laws_built_from: None,
            result_owner: Arc::new(()),
            physics: physics.into(),
            stepping: Default::default(),
            #[cfg(feature = "gpu")]
            physics_device: None,
            frame_timestamp: None,
            elapsed_step: None,
            physics_paused: false,
            view: view.into(),
            node_document,
            gnode_of: HashMap::new(),
            stage_node,
            stage_style: crate::canvas::build::stage_style(None),
            caption_color: None,
            camera: Camera::default(),
            style: dark_scene_style(),
            backdrop: surface_bg(),
            content_backdrop: false,
            content_backdrop_scale: 1.0,
            wash: Default::default(),
            projection_backdrops: Vec::new(),
            generation: 0,
            last_translation_error: None,
            cursor: (0.0, 0.0),
            pan_velocity: (0.0, 0.0),
            fit_visible_on_next_frame: false,
            follow: false,
            middle_drag: None,
            orbit_drag: None,
            drag: None,
            pinned_nodes: HashSet::new(),
            node_tier,
            grammar: Default::default(),
            strategy_regions: Vec::new(),
            mosaic: Default::default(),
            territory_field: false,
            graph_grammar: false,
            grammar_labels_at_rest: false,
            node_font: None,
            caption_min_px: None,
            caption_scale: 1.0,
            looks: Default::default(),
            places: Default::default(),
            body_scratch: Vec::new(),
            sites: Default::default(),
            withdraw_policy: None,
            category_colors: Vec::new(),
            field_drag: None,
            forme_region: None,
            forme_guides: None,
            forme_held: HashSet::new(),
            route: None,
            selected: HashSet::new(),
            first_selected: None,
            selected_links: HashSet::new(),
            selected_link_appearances: HashMap::new(),
            hidden_edges: Default::default(),
            hidden_links: Default::default(),
            hidden_assertions: Default::default(),
            link_path_response: Default::default(),
            occurrence_edges: None,
            physics_view_revision: 0,
            active_field: None,
            hidden_fields: HashSet::new(),
            node_states: Default::default(),
            node_shapes: Default::default(),
            node_faces: HashMap::new(),
            derived_face_palette: DerivedFacePalette::default(),
            derived_face_cache: HashMap::new(),
            node_sizes: Default::default(),
            node_sprites: HashMap::new(),
            node_sprite_hulls: HashMap::new(),
            scene_sprite_textures: HashMap::new(),
            resolved_images: resolved_image_cache::ResolvedImageCache::default(),
            pending_image_requests: BTreeMap::new(),
            requested_images: HashSet::new(),
            ambient: None,
            ambient_tincture: ColorF::new(0.0, 0.0, 0.0, 0.0),
            node_materials: HashMap::new(),
            size_by_degree: false,
            size_by_importance: false,
            size_by_recency: false,
            importance_metric: crate::signals::ImportanceMetric::Degree,
            channels: crate::signals::ChannelRegistry::new(),
            last_strategy_inputs: None,
            strategy_graph_memo: std::sync::Mutex::new(None),
            link_memo: Default::default(),
            strategy_footprint_revision: 0,
            strategy_footprints: HashMap::new(),
            show_community_rings: false,
            offthread_wake: None,
            community_actor: None,
            show_bridge_rings: false,
            bridge_metric: crate::signals::BridgeMetric::default(),
            cluster_by_affinity: false,
            installed_affinity_revision: None,
            content_affinity: None,
            content_affinity_dirty: false,
            affinity_force_installed: false,
            affinity_blend: AffinityBlend::default(),
            gloss_strategy: None,
            gloss_positions: None,
            gloss_cache_inputs: None,
            gloss_overlays: Vec::new(),
            gloss_scope_selection: false,
            gloss_size_by_importance: false,
            weighted_edges: Default::default(),
            height_by_degree: false,
            marquee: None,
            empty_press: None,
            self_link_press: None,
            context_request: None,
            ctrl: false,
            shift: false,
            alt: false,
            view_w: 1024,
            view_h: 600,
            active_strategy: None,
            strategy_positions: None,
            paused_positions: None,
            projection_score: None,
            projection_representations: Default::default(),
            projection_marks: Default::default(),
            graph_view_epoch: 0,
            node_rule_representations: Default::default(),
            node_rule_marks: Default::default(),
            roles: Default::default(),
            physics_law: crate::canvas::PhysicsLaw::Springs,
            physics_overlays: Vec::new(),
            physics_kind_source: crate::canvas::PhysicsKindSource::Site,
            physics_group_source: crate::canvas::PhysicsKindSource::Site,
            meaning: Default::default(),
            physics_mass_source: crate::canvas::PhysicsMassSource::Degree,
            physics_depth_source: crate::canvas::PhysicsDepthSource::Roots,
            physics_composition: None,
            schedule: None,
            dynamics: Default::default(),
            #[cfg(test)]
            law_rebuilds: 0,
            restored_score_hold: None,
            scope: None,
            exact_scope: None,
            folds: Vec::new(),
            fold_press: None,
            fold_badge_nodes: Vec::new(),
            fold_undo: Vec::new(),
            fold_redo: Vec::new(),
            render_gnodes_as_dom: false,
        };
        canvas.channels.bind_graph(&canvas.graph);
        let pages: Vec<NodeKey> = canvas.graph.nodes().map(|(key, _)| key).collect();
        canvas.reconcile_members(&pages);
        canvas.strategy_footprints = canvas
            .graph
            .nodes()
            .map(|(key, _)| (key, canvas.node_size(key)))
            .collect();
        canvas
    }
}
