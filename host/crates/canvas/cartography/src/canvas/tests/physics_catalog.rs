// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The physics catalog: every id builds, every label is plain, a switch does
//! not move a body, and the choice survives a graph reconcile.

use super::*;
use crate::canvas::physics_catalog::{
    CANVAS_PHYSICS_DEPTH_SOURCES, CANVAS_PHYSICS_KIND_SOURCES, CANVAS_PHYSICS_LAWS,
    CANVAS_PHYSICS_MASS_SOURCES, CANVAS_PHYSICS_OVERLAYS, CANVAS_PHYSICS_PROFILES,
    PhysicsDepthSource, PhysicsKindSource, PhysicsLaw, PhysicsMassSource, PhysicsOverlay,
};
use crate::canvas::tests::ThroughView;

/// A canvas with named nodes joined by directed semantic relations, for the
/// petgraph-backed sources. A pair listed more than once gets a different
/// relation kind each time (asserting one kind twice is idempotent), so it
/// carries that many relation cells.
fn wired(urls: &[&str], edges: &[(usize, usize)]) -> (Canvas, Vec<NodeKey>) {
    const KINDS: [mere::profile::intern::TermId; 4] = [
        mere::profile::core::ids::REL_CITES,
        mere::profile::core::ids::REL_QUOTES,
        mere::profile::core::ids::REL_SUMMARIZES,
        mere::profile::core::ids::REL_ELABORATES,
    ];
    let mut canvas = Canvas::new();
    let ids: Vec<uuid::Uuid> = urls
        .iter()
        .map(|url| canvas.open_member_as_new_node(None, url))
        .collect();
    let mut seen: HashMap<(usize, usize), usize> = HashMap::new();
    for &(a, b) in edges {
        let nth = seen.entry((a, b)).or_default();
        assert!(canvas.assert_relation_between_members(
            ids[a],
            ids[b],
            mere::profile::core::iri(KINDS[*nth])
        ));
        *nth += 1;
    }
    let keys = ids
        .iter()
        .map(|id| canvas.graph().get_node_by_id(*id).unwrap().0)
        .collect();
    (canvas, keys)
}

fn lookup<T: Copy>(table: &[(NodeKey, T)], key: NodeKey) -> T {
    table
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
        .unwrap()
}

/// A label in the plain register: a short capitalised phrase, no ids or
/// technical punctuation.
fn is_plain(label: &str) -> bool {
    !label.is_empty()
        && label.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        && label.len() <= 16
        && !label.contains(['.', '_', '-', '(', ')'])
}

fn positions(canvas: &Canvas) -> Vec<(NodeKey, Point2D<f32>)> {
    let mut all: Vec<_> = canvas
        .graph()
        .nodes()
        .map(|(key, _)| (key, canvas.view.position_of(key).unwrap_or_default()))
        .collect();
    all.sort_by_key(|(key, _)| key.index());
    all
}

#[test]
fn every_law_id_round_trips_and_its_label_is_plain() {
    assert_eq!(CANVAS_PHYSICS_LAWS.len(), PhysicsLaw::ALL.len());
    for (id, label) in CANVAS_PHYSICS_LAWS {
        let law = PhysicsLaw::parse(id).unwrap_or_else(|| panic!("{id} parses"));
        assert_eq!(law.id(), *id);
        assert_eq!(law.label(), *label);
        assert!(is_plain(label), "{label} is plain");
    }
    assert_eq!(CANVAS_PHYSICS_OVERLAYS.len(), PhysicsOverlay::ALL.len());
    for (id, label) in CANVAS_PHYSICS_OVERLAYS {
        let overlay = PhysicsOverlay::parse(id).unwrap_or_else(|| panic!("{id} parses"));
        assert_eq!(overlay.id(), *id);
        assert_eq!(overlay.label(), *label);
        assert!(is_plain(label), "{label} is plain");
    }
    assert_eq!(
        CANVAS_PHYSICS_KIND_SOURCES.len(),
        PhysicsKindSource::ALL.len()
    );
    for (id, label) in CANVAS_PHYSICS_KIND_SOURCES {
        let source = PhysicsKindSource::parse(id).unwrap_or_else(|| panic!("{id} parses"));
        assert_eq!(source.id(), *id);
        assert_eq!(source.label(), *label);
        assert!(is_plain(label), "{label} is plain");
    }
    assert_eq!(
        CANVAS_PHYSICS_MASS_SOURCES.len(),
        PhysicsMassSource::ALL.len()
    );
    for (id, label) in CANVAS_PHYSICS_MASS_SOURCES {
        let source = PhysicsMassSource::parse(id).unwrap_or_else(|| panic!("{id} parses"));
        assert_eq!(source.id(), *id);
        assert_eq!(source.label(), *label);
        assert!(is_plain(label), "{label} is plain");
    }
    assert_eq!(
        CANVAS_PHYSICS_DEPTH_SOURCES.len(),
        PhysicsDepthSource::ALL.len()
    );
    for (id, label) in CANVAS_PHYSICS_DEPTH_SOURCES {
        let source = PhysicsDepthSource::parse(id).unwrap_or_else(|| panic!("{id} parses"));
        assert_eq!(source.id(), *id);
        assert_eq!(source.label(), *label);
        assert!(is_plain(label), "{label} is plain");
    }
    assert!(PhysicsLaw::parse("spring").is_none());
    assert!(PhysicsOverlay::parse("").is_none());
}

/// The signature numbers a receipt asserts on: a laid-out path has no
/// overlaps and stretches to about its hop count under Stress; a paused,
/// halted canvas has no energy.
#[test]
fn layout_stats_carry_the_laws_signatures() {
    let (mut canvas, keys) = wired(
        &[
            "https://a.test",
            "https://b.test",
            "https://c.test",
            "https://d.test",
        ],
        &[(0, 1), (1, 2), (2, 3)],
    );
    canvas.set_physics_paused(true);
    for (i, &key) in keys.iter().enumerate() {
        canvas
            .view
            .set_position(key, Point2D::new(i as f32 * 170.0, 0.0));
    }
    let stats = canvas.layout_stats();
    assert_eq!(stats.overlaps, 0);
    assert!(
        (stats.stretch - 3.0).abs() < 1e-3,
        "a straight path stretches to its hops: {}",
        stats.stretch
    );
    assert!(stats.spread > 100.0);
    assert_eq!(stats.energy, 0.0, "halted bodies carry no energy");
    // Fold the path onto one point: every pair overlaps, nothing stretches.
    for &key in &keys {
        canvas.view.set_position(key, Point2D::new(0.0, 0.0));
    }
    let folded = canvas.layout_stats();
    assert_eq!(folded.overlaps, 6);
    assert_eq!(folded.stretch, 0.0);
    assert_eq!(folded.spread, 0.0);
    // The linear form agrees on spread and overlaps, both ways folded.
    let linear = canvas.layout_stats_without_stretch();
    assert_eq!((linear.overlaps, linear.spread), (6, 0.0));
    for (i, &key) in keys.iter().enumerate() {
        // Two touching pairs: 0-1 at 20 apart, 2-3 at 35, the pairs far apart.
        let x = [0.0, 20.0, 900.0, 935.0][i];
        canvas.view.set_position(key, Point2D::new(x, 0.0));
    }
    let (full, linear) = (canvas.layout_stats(), canvas.layout_stats_without_stretch());
    assert_eq!(full.overlaps, 2);
    assert_eq!(linear.overlaps, full.overlaps);
    assert!((linear.spread - full.spread).abs() < 1e-3);
    assert_eq!(linear.stretch, 0.0);
}

/// A proper colouring never puts a kind beside itself; islands each get one.
#[test]
fn coloring_and_island_kinds_read_the_topology() {
    // A path a-b-c, and an island d.
    let (canvas, keys) = wired(
        &[
            "https://a.test",
            "https://b.test",
            "https://c.test",
            "https://d.test",
        ],
        &[(0, 1), (1, 2)],
    );
    let inputs = canvas.law_inputs();
    let coloring = inputs.coloring_groups();
    assert_ne!(lookup(&coloring, keys[0]), lookup(&coloring, keys[1]));
    assert_ne!(lookup(&coloring, keys[1]), lookup(&coloring, keys[2]));
    assert_eq!(
        lookup(&coloring, keys[0]),
        lookup(&coloring, keys[2]),
        "a path is two-colourable"
    );
    let islands = inputs.component_groups();
    assert_eq!(lookup(&islands, keys[0]), lookup(&islands, keys[2]));
    assert_ne!(lookup(&islands, keys[0]), lookup(&islands, keys[3]));
    let (kinds, count) = inputs.kinds(PhysicsKindSource::Coloring);
    assert_eq!(count, 2);
    assert_ne!(lookup(&kinds, keys[0]), lookup(&kinds, keys[1]));
}

/// The most linked-to node outranks its linkers, and the weights average one.
#[test]
fn page_rank_weights_favour_the_linked_to() {
    let (canvas, keys) = wired(
        &[
            "https://a.test",
            "https://b.test",
            "https://c.test",
            "https://hub.test",
        ],
        &[(0, 3), (1, 3), (2, 3)],
    );
    let inputs = canvas.law_inputs();
    let weights = inputs.page_rank_weights();
    drop(inputs);
    let hub = lookup(&weights, keys[3]);
    assert!(
        hub > lookup(&weights, keys[0]) * 2.0,
        "the hub outranks a linker: {hub}"
    );
    let mean = weights.iter().map(|(_, w)| w).sum::<f32>() / weights.len() as f32;
    assert!((mean - 1.0).abs() < 1e-3, "weights average one, got {mean}");
    // And it is the mass source Orbit and the hub overlays read.
    let mut canvas = canvas;
    canvas
        .pick_overlays(vec![PhysicsOverlay::HubGravity])
        .unwrap();
    canvas.pick_mass(PhysicsMassSource::PageRank);
    assert!(
        canvas.physics_forces_are_graph_bound(),
        "ranked hub weights follow the topology"
    );
    canvas.pick_law(PhysicsLaw::Orbit).unwrap();
    assert!(canvas.law_force_count() >= 3);
}

/// Layers survive a cycle and order a chain; dominators count from the focus.
#[test]
fn layer_and_focus_depths_order_the_graph() {
    // a -> b -> c -> a (a cycle), c -> d, and e unreachable.
    let (mut canvas, keys) = wired(
        &[
            "https://a.test",
            "https://b.test",
            "https://c.test",
            "https://d.test",
            "https://e.test",
        ],
        &[(0, 1), (1, 2), (2, 0), (2, 3)],
    );
    let inputs = canvas.law_inputs();
    let layers = inputs.layer_depths();
    let (a, b, c, d) = (
        lookup(&layers, keys[0]),
        lookup(&layers, keys[1]),
        lookup(&layers, keys[2]),
        lookup(&layers, keys[3]),
    );
    assert!(d > c, "d sits below c: {d} > {c}");
    // One arc of the cycle is cut; the other two still order their ends.
    let ordered = [(a, b), (b, c), (c, a)]
        .iter()
        .filter(|(x, y)| y > x)
        .count();
    assert_eq!(
        ordered, 2,
        "two of the three cycle arcs keep their order: {a} {b} {c}"
    );
    // Depth from the focus counts dominators; the unreachable node sits below all.
    let focus = inputs.focus_depths(Some(keys[0]));
    assert_eq!(lookup(&focus, keys[0]), 0);
    assert_eq!(lookup(&focus, keys[1]), 1);
    assert_eq!(lookup(&focus, keys[2]), 2);
    assert_eq!(lookup(&focus, keys[3]), 3);
    assert_eq!(
        lookup(&focus, keys[4]),
        4,
        "the unreachable node is one below the deepest"
    );
    // Without a focus the Focus source is the Roots source.
    assert_eq!(inputs.focus_depths(None), inputs.root_depths());
    drop(inputs);
    canvas
        .pick_overlays(vec![PhysicsOverlay::DepthGravity])
        .unwrap();
    canvas.pick_depth(PhysicsDepthSource::Layers);
    assert_eq!(canvas.law_force_count(), 4, "springs and the depth overlay");
}

/// The skeleton is a spanning tree that prefers the pairs with more relations,
/// and Stress reads those pairs as shorter.
#[test]
fn skeleton_and_weighted_stress_read_multiplicity() {
    // A triangle a-b-c, with b-c joined three times.
    let (mut canvas, keys) = wired(
        &["https://a.test", "https://b.test", "https://c.test"],
        &[(0, 1), (0, 2), (1, 2), (1, 2), (1, 2)],
    );
    let inputs = canvas.law_inputs();
    let tree = inputs.skeleton_edges();
    assert_eq!(
        tree.len(),
        2,
        "a spanning tree of three nodes has two edges"
    );
    let joins = |x: NodeKey, y: NodeKey| {
        tree.iter()
            .any(|(p, q)| (*p == x && *q == y) || (*p == y && *q == x))
    };
    assert!(
        joins(keys[1], keys[2]),
        "the thrice-joined pair is in the tree"
    );
    let distances = inputs.weighted_distances();
    let dist = |x: NodeKey, y: NodeKey| {
        distances
            .iter()
            .find(|(p, q, _)| (*p == x && *q == y) || (*p == y && *q == x))
            .map(|(_, _, d)| *d)
            .unwrap()
    };
    assert!(
        (dist(keys[1], keys[2]) - 1.0 / 3.0).abs() < 1e-5,
        "three relations are a third of a hop"
    );
    assert!((dist(keys[0], keys[1]) - 1.0).abs() < 1e-5);
    drop(inputs);
    canvas.pick_law(PhysicsLaw::Still).unwrap();
    canvas
        .pick_overlays(vec![PhysicsOverlay::Skeleton])
        .unwrap();
    assert_eq!(canvas.law_force_count(), 2, "the hold and the tree");
    assert!(
        canvas.physics_forces_are_graph_bound(),
        "the tree follows the topology"
    );
    assert!(canvas.pick_profile("skeleton"));
    assert_eq!(canvas.view().profile_id(), Some("skeleton"));
}

#[test]
fn every_law_and_overlay_builds_on_the_sample_graph_without_moving_a_body() {
    let mut canvas = Canvas::with_sample_graph();
    canvas.set_physics_paused(true);
    let before = positions(&canvas);
    for law in PhysicsLaw::ALL {
        canvas.pick_law(law).unwrap();
        assert_eq!(canvas.view().law, law);
        let expected_min = if law == PhysicsLaw::Still { 0 } else { 1 };
        assert!(
            canvas.law_force_count() >= expected_min,
            "{} builds its forces",
            law.id()
        );
        assert_eq!(
            positions(&canvas),
            before,
            "{} switch moved a body",
            law.id()
        );
    }
    // The last law is Density, which refuses overlays; the toggles run on Springs.
    canvas.pick_law(PhysicsLaw::Springs).unwrap();
    for overlay in PhysicsOverlay::ALL {
        assert!(
            canvas.toggle_overlay(overlay),
            "{} toggles on",
            overlay.id()
        );
        assert_eq!(
            positions(&canvas),
            before,
            "{} switch moved a body",
            overlay.id()
        );
    }
    assert_eq!(canvas.view().overlays.len(), PhysicsOverlay::ALL.len());
    // Still + every overlay: the hold, then exactly one force per overlay.
    canvas.pick_law(PhysicsLaw::Still).unwrap();
    assert_eq!(canvas.law_force_count(), PhysicsOverlay::ALL.len() + 1);
    for overlay in PhysicsOverlay::ALL {
        assert!(
            !canvas.toggle_overlay(overlay),
            "{} toggles off",
            overlay.id()
        );
    }
    assert_eq!(canvas.law_force_count(), 1, "still is the hold alone");
    for source in PhysicsKindSource::ALL {
        canvas.pick_law(PhysicsLaw::Kinds).unwrap();
        canvas.pick_kind(source);
        assert_eq!(canvas.view().kind, source);
        assert!(
            canvas.law_force_count() >= 2,
            "kinds by {} builds",
            source.id()
        );
    }
}

/// Density takes only the three overlays F73 named, converted (Hub room,
/// Centre and Tide, F81), and refuses the rest, with a reason, through every
/// setter: adding them, toggling one, switching to Density with some live,
/// and a whole choice. Springs, the control, takes them all.
#[test]
fn density_refuses_all_but_its_three_overlays_with_a_reason() {
    use crate::canvas::PhysicsChoice;
    let mut canvas = Canvas::with_sample_graph();
    canvas.pick_law(PhysicsLaw::Density).unwrap();
    let refused = canvas
        .pick_overlays(vec![
            PhysicsOverlay::GravityLocus,
            PhysicsOverlay::Tide,
            PhysicsOverlay::GridSnap,
        ])
        .unwrap_err();
    assert_eq!(refused.law, PhysicsLaw::Density);
    assert_eq!(refused.refused, [PhysicsOverlay::GridSnap]);
    assert!(
        refused
            .reason
            .starts_with("Density takes only Hub room, Centre and Tide")
    );
    assert_eq!(
        canvas.view().overlays,
        &[PhysicsOverlay::GravityLocus, PhysicsOverlay::Tide]
    );
    assert_eq!(
        canvas.law_force_count(),
        3,
        "Density, the centre and the tide"
    );
    assert!(!canvas.toggle_overlay(PhysicsOverlay::Tide), "toggled off");
    assert_eq!(canvas.view().overlays, &[PhysicsOverlay::GravityLocus]);
    assert!(!canvas.toggle_overlay(PhysicsOverlay::Skeleton));
    assert_eq!(canvas.view().overlays, &[PhysicsOverlay::GravityLocus]);
    assert!(canvas.toggle_overlay(PhysicsOverlay::DegreeRepulsion));
    // The control: Springs takes them.
    canvas.pick_law(PhysicsLaw::Springs).unwrap();
    canvas
        .pick_overlays(vec![PhysicsOverlay::GravityLocus, PhysicsOverlay::GridSnap])
        .unwrap();
    assert_eq!(
        canvas.law_force_count(),
        5,
        "springs' three and two overlays"
    );
    // Switching to Density with overlays live applies the law, drops the
    // ones it refuses, and says which.
    let dropped = canvas.pick_law(PhysicsLaw::Density).unwrap_err();
    assert_eq!(dropped.refused, [PhysicsOverlay::GridSnap]);
    assert_eq!(canvas.view().law, PhysicsLaw::Density);
    assert_eq!(canvas.view().overlays, &[PhysicsOverlay::GravityLocus]);
    assert_eq!(canvas.law_force_count(), 2);
    // A whole choice: the law, the sources and the admitted overlay apply,
    // the rest are refused.
    let choice = PhysicsChoice {
        law: PhysicsLaw::Density,
        overlays: vec![PhysicsOverlay::HubGravity, PhysicsOverlay::DegreeRepulsion],
        mass: PhysicsMassSource::PageRank,
        ..PhysicsChoice::default()
    };
    let refused = canvas.pick(&choice).unwrap_err();
    assert_eq!(refused.refused, [PhysicsOverlay::HubGravity]);
    assert_eq!(canvas.view().mass, PhysicsMassSource::PageRank);
    assert_eq!(canvas.view().overlays, &[PhysicsOverlay::DegreeRepulsion]);
    // No profile pairs a law with an overlay it refuses.
    for profile in CANVAS_PHYSICS_PROFILES {
        assert!(
            profile
                .overlays
                .iter()
                .all(|o| profile.law.refuses(*o).is_none()),
            "{} mixes overlays into {}",
            profile.id,
            profile.law.id()
        );
    }
}

#[path = "physics_catalog/profiles.rs"]
mod profiles;

/// A descriptor made from the canvas's own inputs (the registry-served ones, over
/// a real graph with a hub, a multiple relation and an island) builds the same
/// forces as the in-process path, for every law and overlay and over every
/// source: the declared terms and the force counts match. The engine's own test
/// runs the bodies; this one keeps the graph-reading constructors honest.
#[test]
fn a_force_set_descriptor_builds_what_law_forces_builds_over_a_real_graph() {
    use seiche::catalog::{LawSources, build_force_set};
    let (canvas, keys) = wired(
        &[
            "https://a.test/x",
            "https://b.test/y",
            "https://c.test/z",
            "https://hub.test/h",
            "https://iso.test/i",
        ],
        &[(0, 3), (1, 3), (2, 3), (0, 1), (0, 1)],
    );
    let inputs = canvas.law_inputs();
    let terms = |forces: &[Box<dyn seiche::Force>]| -> Vec<Vec<seiche::Term>> {
        forces.iter().map(|f| f.terms().to_vec()).collect()
    };
    let check = |law: PhysicsLaw, overlays: &[PhysicsOverlay], sources: LawSources| {
        let direct = inputs.composed(law, None, overlays, sources);
        let descriptor = inputs.describe(law, None, overlays, sources);
        let built = build_force_set(&descriptor);
        assert_eq!(direct.len(), built.len(), "{law:?} {overlays:?}");
        assert_eq!(terms(&direct), terms(&built), "{law:?} {overlays:?}");
    };
    let sources = LawSources {
        focus: Some(keys[0]),
        ..LawSources::bare()
    };
    for law in PhysicsLaw::ALL {
        check(law, &[], sources);
        for overlay in PhysicsOverlay::ALL {
            check(law, &[overlay], sources);
        }
    }
    for kind in PhysicsKindSource::ALL {
        for mass in PhysicsMassSource::ALL {
            for depth in PhysicsDepthSource::ALL {
                let s = LawSources {
                    kind,
                    groups: kind,
                    mass,
                    depth,
                    ..sources
                };
                check(PhysicsLaw::Kinds, &PhysicsOverlay::ALL, s);
                check(PhysicsLaw::Orbit, &PhysicsOverlay::ALL, s);
            }
        }
    }
}
