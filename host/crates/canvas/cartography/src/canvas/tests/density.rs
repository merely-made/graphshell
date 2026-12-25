use super::*;
use crate::canvas::physics_catalog::PhysicsLaw;
use crate::canvas::tests::ThroughView;
use kernel::graph::apply::{add_node, assert_relation};

pub(super) fn generated(nodes: usize, seed: u64) -> Graph {
    let mut graph = Graph::new();
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let keys: Vec<_> = (0..nodes)
        .map(|index| {
            let id = uuid::Uuid::from_u128((u128::from(seed) << 64) | index as u128);
            add_node(
                &mut graph,
                Some(id),
                format!("https://node-{index}.generated.test/"),
                PortablePoint::new(0.0, 0.0),
            )
        })
        .collect();
    for index in 1..nodes {
        let earlier = (next() % index as u64) as usize;
        assert_relation(&mut graph, keys[index], keys[earlier], hyperlink());
    }
    for _ in 0..nodes / 2 {
        let from = (next() % nodes as u64) as usize;
        let to = (next() % nodes as u64) as usize;
        if from != to {
            assert_relation(&mut graph, keys[from], keys[to], hyperlink());
        }
    }
    graph
}

pub(super) fn seeded(graph: Graph, spacing: f32) -> Canvas {
    let mut canvas = Canvas::with_graph(graph);
    canvas.set_layout_strategy(None);
    let mut keys: Vec<NodeKey> = canvas.graph().nodes().map(|(k, _)| k).collect();
    keys.sort_by_key(|k| k.index());
    canvas.physics.seed(
        keys.iter()
            .enumerate()
            .map(|(i, &k)| {
                let a = i as f32 * 2.399_963;
                let r = spacing * (i as f32 + 0.5).sqrt();
                (k, Point2D::new(r * a.cos(), r * a.sin()))
            })
            .collect(),
    );
    canvas.physics.refresh(&mut canvas.view);
    canvas
}

pub(super) fn run(canvas: &mut Canvas, ticks: u32) {
    canvas.physics.settle(ticks);
    for _ in 0..ticks {
        canvas.physics.advance_frame(&mut canvas.view);
    }
}

pub(super) fn uniform(n: u128) -> Graph {
    let mut graph = Graph::new();
    for i in 0..n {
        add_node(
            &mut graph,
            Some(uuid::Uuid::from_u128(i + 1)),
            format!("https://u{i}.test/"),
            PortablePoint::new(0.0, 0.0),
        );
    }
    graph
}

pub(super) fn until_settled(canvas: &mut Canvas, limit: u32) -> u32 {
    for tick in 1..=limit {
        if !canvas.physics.advance_frame(&mut canvas.view) {
            return tick;
        }
    }
    limit
}

pub(super) fn seeded_dealt(graph: Graph, turn: f32, deal: u64) -> Canvas {
    let mut canvas = Canvas::with_graph(graph);
    canvas.set_layout_strategy(None);
    let mut keys: Vec<NodeKey> = canvas.graph().nodes().map(|(k, _)| k).collect();
    keys.sort_by_key(|k| k.index());
    if deal != 0 {
        let mut state = deal.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        for i in (1..keys.len()).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            keys.swap(i, (state % (i as u64 + 1)) as usize);
        }
    }
    canvas.physics.seed(
        keys.iter()
            .enumerate()
            .map(|(i, &k)| {
                let a = i as f32 * 2.399_963 + turn;
                let r = 40.0 * (i as f32 + 0.5).sqrt();
                (k, Point2D::new(r * a.cos(), r * a.sin()))
            })
            .collect(),
    );
    canvas.physics.refresh(&mut canvas.view);
    canvas
}

pub(super) fn dealt(graph: &Graph, k: u64) -> Canvas {
    seeded_dealt(graph.clone(), k as f32 * 2.399_963, k + 1)
}

const ALL_STARTS: std::ops::Range<u64> = 0..16;

struct Settled {
    seed: crate::canvas::physics_catalog::LayoutStats,
    end: crate::canvas::physics_catalog::LayoutStats,
    ticks: u32,
}

fn settle_from(mut canvas: Canvas) -> Settled {
    let seed = canvas.layout_stats();
    canvas.pick_law(PhysicsLaw::Density).unwrap();
    let ticks = until_settled(&mut canvas, 60 * 122);
    assert!(
        !canvas.physics_tick_demand().0,
        "the flow reports stopped before the rank is read"
    );
    Settled {
        seed,
        end: canvas.layout_stats(),
        ticks,
    }
}

fn springs_from(mut canvas: Canvas) -> f32 {
    canvas.pick_law(PhysicsLaw::Springs).unwrap();
    run(&mut canvas, 900);
    canvas.layout_stats().mass_area_rank
}

fn holds_the_bar(name: &str, graph: Graph, starts: std::ops::Range<u64>, floor: f32) {
    let mut ranks = Vec::new();
    for k in starts.clone() {
        let run = settle_from(dealt(&graph, k));
        let springs = springs_from(dealt(&graph, k));
        eprintln!(
            "{name} start {k}: rank {:.3} (seed {:.3}) cv {:.3} (seed {:.3}) overlaps {} after {} ticks; springs {springs:.3}",
            run.end.mass_area_rank,
            run.seed.mass_area_rank,
            run.end.density_cv,
            run.seed.density_cv,
            run.end.overlaps,
            run.ticks
        );
        assert!(
            springs < 0.0,
            "{name} start {k}: springs reads {springs:.3}"
        );
        ranks.push(run.end.mass_area_rank);
    }
    let mean = ranks.iter().sum::<f32>() / ranks.len() as f32;
    let at_eight = ranks.iter().filter(|r| **r >= 0.8).count();
    eprintln!(
        "{name}: mean {mean:.3}, {at_eight} of {} at 0.8 or more",
        ranks.len()
    );
    for (k, rank) in starts.zip(&ranks) {
        assert!(
            *rank >= floor,
            "{name} start {k}: rank {rank:.3} under {floor}"
        );
    }
}

#[test]
#[ignore = "release receipt: the module doc's one line runs it"]
fn density_holds_the_bar_on_fifty_nodes_from_all_sixteen_starts() {
    holds_the_bar("gen-50", generated(50, 3), ALL_STARTS, 0.7);
}

#[test]
#[ignore = "release receipt: the module doc's one line runs it"]
fn density_holds_the_bar_on_the_generated_graph_from_all_sixteen_starts() {
    holds_the_bar("gen-200", generated(200, 7), ALL_STARTS, 0.68);
}

fn rises_and_evens(starts: std::ops::Range<u64>) {
    let graph = crate::canvas::build::sample_graph();
    for k in starts {
        let run = settle_from(dealt(&graph, k));
        eprintln!(
            "sample start {k}: rank {:.3} (seed {:.3}) cv {:.3} (seed {:.3}) after {} ticks",
            run.end.mass_area_rank,
            run.seed.mass_area_rank,
            run.end.density_cv,
            run.seed.density_cv,
            run.ticks
        );
        assert!(
            run.end.mass_area_rank > run.seed.mass_area_rank,
            "sample start {k}: rank {:.3} not above the seed's {:.3}",
            run.end.mass_area_rank,
            run.seed.mass_area_rank
        );
        assert!(
            run.end.density_cv < run.seed.density_cv,
            "sample start {k}: cv {:.3} not under the seed's {:.3}",
            run.end.density_cv,
            run.seed.density_cv
        );
    }
}

#[test]
fn density_on_the_sample_rises_and_evens_past_the_settle_budget() {
    let graph = crate::canvas::build::sample_graph();
    let mut canvas = dealt(&graph, 0);
    let seed = canvas.layout_stats();
    canvas.pick_law(PhysicsLaw::Density).unwrap();
    for _ in 0..crate::canvas::SETTLE_TICKS + 30 {
        canvas.physics.advance_frame(&mut canvas.view);
    }
    assert!(canvas.is_settling(), "still flowing after the budget");
    let now = canvas.layout_stats();
    eprintln!(
        "sample start 0 after {} ticks: rank {:.3} (seed {:.3}) cv {:.3} (seed {:.3})",
        crate::canvas::SETTLE_TICKS + 30,
        now.mass_area_rank,
        seed.mass_area_rank,
        now.density_cv,
        seed.density_cv
    );
    assert!(
        now.mass_area_rank > seed.mass_area_rank,
        "rank {:.3} not above the seed's {:.3}",
        now.mass_area_rank,
        seed.mass_area_rank
    );
    assert!(
        now.density_cv < seed.density_cv,
        "cv {:.3} not under the seed's {:.3}",
        now.density_cv,
        seed.density_cv
    );
    let mut springs = dealt(&graph, 0);
    springs.pick_law(PhysicsLaw::Springs).unwrap();
    for _ in 0..crate::canvas::SETTLE_TICKS + 30 {
        springs.physics.advance_frame(&mut springs.view);
    }
    assert!(!springs.is_settling(), "springs rests after its budget");
}

#[test]
#[ignore = "release receipt: the module doc's one line runs it"]
fn density_on_the_sample_rises_and_evens_from_all_sixteen_starts() {
    rises_and_evens(ALL_STARTS);
}

#[test]
#[ignore = "release receipt: the module doc's one line runs it"]
fn uniform_mass_spreads_evenly() {
    let mut canvas = seeded(uniform(60), 14.0);
    canvas.pick_law(PhysicsLaw::Density).unwrap();
    run(&mut canvas, 2);
    let before = canvas.layout_stats().density_cv;
    let ticks = until_settled(&mut canvas, 60 * 122);
    assert!(!canvas.physics_tick_demand().0, "the flow reports stopped");
    let after = canvas.layout_stats();
    eprintln!(
        "uniform stopped after {ticks} ticks: cv {:.3} (seed {before:.3}), overlaps {}",
        after.density_cv, after.overlaps
    );
    assert!(
        after.density_cv < 0.25,
        "uniform mass cv {:.3}",
        after.density_cv
    );
    assert!(after.density_cv < before, "evener than the clump");
    assert_eq!(after.overlaps, 0, "no overlaps once spread");
}
