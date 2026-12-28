use super::*;
use crate::canvas::PhysicsLaw;
use kernel::graph::apply::{GraphDelta, apply_graph_delta};
use kernel::graph::NavigationTrigger;
use layout_dom_api::{LayoutDom, LocalName, Namespace};
use mere::model::RelationSelector;
use mere::profile::core::ids::{
    REL_CITES, REL_CONTRADICTS, REL_HYPERLINK, REL_SUPPORTS, REL_USER_GROUPED,
};

const PREDICATES: [mere::profile::intern::TermId; 5] = [
    REL_CITES,
    REL_CONTRADICTS,
    REL_HYPERLINK,
    REL_SUPPORTS,
    REL_USER_GROUPED,
];

pub(crate) struct Dice(pub u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % sides.max(1)
    }

    fn page(&mut self, canvas: &Canvas) -> Option<NodeKey> {
        let pages: Vec<NodeKey> = canvas.graph.nodes().map(|(key, _)| key).collect();
        pages.get(self.roll(pages.len())).copied()
    }
}

pub(crate) fn mixed_canvas() -> Canvas {
    let (graph, _) = crate::canvas::build_tests::shown_content_graph();
    let mut canvas = Canvas::with_graph(graph);
    canvas.resize(800, 600);
    canvas
}

pub(crate) fn random_edit(canvas: &mut Canvas, dice: &mut Dice) {
    let (Some(from), Some(to)) = (dice.page(canvas), dice.page(canvas)) else {
        canvas.open_member_as_new_node(None, "https://first.example/");
        return;
    };
    let member = canvas.graph.get_node(from).unwrap().id;
    let other = canvas.graph.get_node(to).unwrap().id;
    let predicate = PREDICATES[dice.roll(PREDICATES.len())];
    match dice.roll(16) {
        0..=2 => {
            let url = format!("https://site{}.example/{}", dice.roll(5), dice.0);
            canvas.ingest_graph(|graph| {
                let page = graph.add_node(url, PortablePoint::zero());
                graph.assert_relation(from, page, kernel::graph::RelationClaim::of(predicate));
                false
            });
        },
        3 => {
            canvas.ingest_graph(|graph| graph.remove_node(from));
        },
        4..=7 => {
            canvas.ingest_graph(|graph| {
                graph.assert_relation(from, to, kernel::graph::RelationClaim::of(predicate));
                true
            });
        },
        8 | 9 => {
            let selector = RelationSelector::predicate(mere::profile::core::iri(predicate));
            canvas.ingest_graph(|graph| graph.retract_relations(from, to, selector) > 0);
        },
        10 => {
            canvas.ingest_graph(|graph| {
                let step = GraphDelta::AppendTraversal {
                    from,
                    to,
                    trigger: NavigationTrigger::LinkClick,
                    timestamp_ms: Some(1_000),
                };
                let _ = apply_graph_delta(graph, step);
                true
            });
        },
        11 => {
            let resources: Vec<_> = canvas.graph.resource_nodes().map(|held| held.id()).collect();
            let shown = resources.get(dice.roll(resources.len() + 1)).copied();
            canvas.ingest_graph(|graph| {
                let step = GraphDelta::ReplaySetShownResourceById {
                    surface_id: member,
                    resource_id: shown,
                };
                let _ = apply_graph_delta(graph, step);
                true
            });
        },
        12 => {
            canvas.set_node_title_for(member, format!("Title {}", dice.0));
        },
        13 => {
            canvas.hide_edge_between_members(member, other);
        },
        14 => {
            let link = canvas.held_links().first().map(|held| held.appearance.key.clone());
            canvas.set_hidden_link_keys(link);
        },
        _ => {
            canvas.show_all_links();
            canvas.set_selected_members(&[member, other]);
        },
    }
}

fn assert_as_rebuilt(canvas: &mut Canvas, step: usize) {
    let live: HashMap<NodeKey, uuid::Uuid> = canvas
        .graph
        .nodes()
        .map(|(key, node)| (key, node.id))
        .collect();
    let sizes: HashMap<NodeKey, f32> = live
        .keys()
        .map(|&key| (key, canvas.node_size(key)))
        .collect();
    assert_eq!(canvas.strategy_footprints, sizes, "sizes after edit {step}");
    let members: HashMap<NodeKey, uuid::Uuid> = canvas
        .map_scene
        .members()
        .map(|(key, (id, _))| (key, id))
        .collect();
    assert_eq!(members, live, "members after edit {step}");
    let mut described: Vec<_> = canvas.member_actions().keys().copied().collect();
    let mut ids: Vec<_> = live.values().copied().collect();
    described.sort_unstable();
    ids.sort_unstable();
    assert_eq!(described, ids, "descriptions after edit {step}");

    let mut fresh = Canvas::with_graph(canvas.graph.clone());
    fresh.resize(800, 600);
    fresh.set_size_by_degree(true);
    fresh.frame(800, 600);
    canvas.frame(800, 600);
    let mut placed: Vec<NodeKey> = canvas.view.positions().map(|(key, _)| key).collect();
    let mut pages: Vec<NodeKey> = live.keys().copied().collect();
    placed.sort_unstable();
    pages.sort_unstable();
    assert_eq!(placed, pages, "bodies after edit {step}");
    for page in pages {
        assert_eq!(
            canvas.looks.look(page),
            fresh.looks.look(page),
            "look of {page:?} after edit {step}"
        );
    }
}

#[test]
fn any_run_of_edits_leaves_the_map_as_a_rebuild_would() {
    let mut canvas = mixed_canvas();
    canvas.set_size_by_degree(true);
    canvas.reconcile_derived();
    let mut dice = Dice(11);
    for step in 0..400 {
        let held = canvas.graph.structural_input_key();
        let (before, hides) = (canvas.controller_edges(), canvas.hide_edits());
        random_edit(&mut canvas, &mut dice);
        let changes = canvas.graph.changes_since(held).unwrap();
        if changes.pairs.is_empty() && canvas.hide_edits() == hides {
            assert_eq!(canvas.controller_edges(), before, "links after edit {step}");
        }
        assert_as_rebuilt(&mut canvas, step);
    }
    assert!(canvas.graph.node_count() > 10, "the run kept some pages");
}

fn drawn(canvas: &mut Canvas) -> Vec<String> {
    let (scene, _) = canvas.frame(800, 600);
    let placed = |op: &netrender::SceneOp| {
        let text = format!("{op:?}");
        let Some((before, after)) = text.split_once("transform_id: ") else {
            return text;
        };
        let end = after
            .find(|digit: char| !digit.is_ascii_digit())
            .unwrap_or(after.len());
        let held: usize = after[..end].parse().unwrap();
        format!("{before}{:?}{}", scene.transforms[held], &after[end..])
    };
    let mut drawn: Vec<String> = scene.ops.iter().map(placed).collect();
    let dom = canvas.node_document.dom();
    let (space, name) = (Namespace::from(""), LocalName::from("class"));
    drawn.extend(canvas.node_tier.assigner.holders().map(|(id, slot)| {
        let page = canvas.map_scene.page(id).unwrap();
        let class = dom.attribute(canvas.node_tier.dom[slot].gnode, &space, &name).unwrap_or_default();
        format!("{page:?} is {class}")
    }));
    if canvas.gpu_node_tier_active() {
        let cpu = &canvas.node_tier.cpu;
        for (name, words) in [
            ("place", &cpu.positions),
            ("row", &cpu.attrs),
            ("link", &cpu.links),
        ] {
            let rows = words.chunks_exact(4).enumerate();
            drawn.extend(rows.map(|(at, row)| format!("{name} {at} is {row:x?}")));
        }
        drawn.push(format!("order is {:?}", cpu.order));
        drawn.push(format!("arrows are {:?}", cpu.arrows));
    }
    drawn.sort_unstable();
    drawn
}

fn redrawn_from_the_start(canvas: &Canvas, seated: &[NodeKey]) -> Vec<String> {
    let mut fresh = Canvas::with_graph(canvas.graph.clone());
    fresh.resize(800, 600);
    fresh.set_size_by_degree(true);
    fresh.set_graph_grammar(canvas.graph_grammar());
    fresh.node_tier.forced = canvas.node_tier.forced;
    fresh.set_max_dom_gnodes(canvas.node_tier.max_dom);
    let ids: Vec<_> = seated.iter().map(|&key| fresh.map_scene.primary(key).unwrap()).collect();
    fresh.node_tier.assigner.assign(&ids);
    let places: Vec<(NodeKey, PortablePoint)> = canvas
        .view
        .positions()
        .map(|(key, at)| (key, PortablePoint::new(at.x, at.y)))
        .collect();
    fresh.set_physics_paused(true);
    fresh.land_paused_positions(&places);
    fresh.set_physics_paused(false);
    fresh.park_physics();
    fresh.camera = canvas.camera.clone();
    fresh.selected = canvas.selected.clone();
    fresh.grammar = canvas.grammar.clone();
    *fresh.hidden_edges = canvas.hidden_edges.clone();
    *fresh.hidden_links = canvas.hidden_links.clone();
    *fresh.hidden_assertions = canvas.hidden_assertions.clone();
    drawn(&mut fresh)
}

#[test]
fn any_run_of_edits_draws_what_a_rebuild_draws() {
    for (grammar, gpu, seed) in [
        (false, false, 23),
        (true, false, 24),
        (false, true, 25),
        (true, true, 26),
    ] {
        let mut canvas = mixed_canvas();
        canvas.set_size_by_degree(true);
        canvas.set_graph_grammar(grammar);
        canvas.node_tier.forced = gpu;
        canvas.set_max_dom_gnodes(5);
        canvas.fit_visible();
        let mut dice = Dice(seed);
        for step in 0..60 {
            random_edit(&mut canvas, &mut dice);
            canvas.frame(800, 600);
            canvas.park_physics();
            canvas.fit_visible();
            let seated: Vec<NodeKey> = canvas.node_tier.assigner.holders().map(|(id, _)| canvas.map_scene.page(id).unwrap()).collect();
            let kept = drawn(&mut canvas);
            let fresh = redrawn_from_the_start(&canvas, &seated);
            let differs = (0..kept.len().max(fresh.len())).find(|&at| kept.get(at) != fresh.get(at));
            if let Some(at) = differs {
                panic!(
                    "drawing {at} after edit {step}, grammar {grammar}, gpu {gpu}\n kept {:?}\nfresh {:?}",
                    kept.get(at),
                    fresh.get(at)
                );
            }
        }
    }
}

#[test]
fn a_title_or_a_selection_leaves_physics_sizes_and_links_alone() {
    let mut canvas = mixed_canvas();
    canvas.pick_law(PhysicsLaw::Kinds).unwrap();
    canvas.reconcile_derived();
    let held = canvas.held_links();
    let (laws, sizes) = (canvas.law_rebuilds(), canvas.strategy_footprint_revision);
    let page = canvas.graph.nodes().next().unwrap().0;
    let member = canvas.graph.get_node(page).unwrap().id;
    canvas.set_node_title_for(member, "Another title".into());
    assert_eq!(canvas.law_rebuilds(), laws);
    assert_eq!(canvas.strategy_footprint_revision, sizes);
    assert!(std::sync::Arc::ptr_eq(&held, &canvas.held_links()));

    canvas.ingest_graph(|graph| {
        let step = GraphDelta::SetNodeUrl {
            key: page,
            new_url: "https://elsewhere.example/".into(),
        };
        let _ = apply_graph_delta(graph, step);
        true
    });
    assert_eq!(
        canvas.law_rebuilds(),
        laws + 1,
        "a page on another site may pull elsewhere"
    );
    canvas.open_member_as_new_node(None, "https://new.example/");
    assert_eq!(canvas.law_rebuilds(), laws + 2);
}

#[test]
fn a_resting_map_wakes_only_for_an_edit_that_can_move_pages() {
    let mut canvas = mixed_canvas();
    canvas.pick_law(PhysicsLaw::Kinds).unwrap();
    let pages: Vec<NodeKey> = canvas.graph.nodes().map(|(key, _)| key).collect();
    let page = pages[0];
    let node_id = canvas.graph.get_node(page).unwrap().id;
    let wakes = |canvas: &mut Canvas, edit: GraphDelta| {
        canvas.park_physics();
        assert!(canvas.ingest_graph(|graph| {
            let _ = apply_graph_delta(graph, edit);
            true
        }));
        canvas.is_settling()
    };
    let title = "Loaded".to_string();
    let new_url = "https://elsewhere.example/".to_string();
    let visit = |timestamp_ms| GraphDelta::ReplayTouchNodeLastVisitedById {
        node_id,
        timestamp_ms,
    };
    assert!(!wakes(&mut canvas, GraphDelta::SetNodeTitle { key: page, title }));
    assert_eq!(canvas.graph.get_node(page).unwrap().title, "Loaded");
    assert!(!wakes(&mut canvas, visit(9_000)));
    assert!(wakes(&mut canvas, GraphDelta::SetNodeUrl { key: page, new_url }));
    assert!(canvas.ingest_graph(|graph| graph.remove_node(pages[1])));
    assert!(canvas.is_settling());

    canvas.set_size_by_recency(true);
    assert!(wakes(&mut canvas, visit(9_000_000_000_000)));
}

#[test]
fn setting_a_copy_of_the_same_graph_starts_over() {
    let mut canvas = mixed_canvas();
    canvas.set_size_by_degree(true);
    canvas.reconcile_derived();
    let copy = canvas.graph.clone();
    canvas.set_graph(copy);
    assert_as_rebuilt(&mut canvas, 0);
}
