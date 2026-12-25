use std::collections::HashMap;

use kernel::geometry::PortablePoint;
use kernel::graph::fixtures::GraphFixtures;
use kernel::graph::{Graph, NodeKey};

pub const SITES: [&str; 4] = ["news", "wiki", "blog", "forum"];

pub const TITLES: [[&str; 8]; 4] = [
    [
        "Jupiter's moons through a backyard telescope",
        "How neutron stars form after a supernova",
        "The James Webb Space Telescope's first deep field",
        "Why Mars looks red in the night sky",
        "A beginner's map of the constellations",
        "Measuring the distance to faraway galaxies",
        "Saturn's rings explained",
        "Watching a total solar eclipse safely",
    ],
    [
        "Slow-braised beef short ribs with red wine",
        "How to make fresh pasta dough by hand",
        "Crispy roast potatoes with garlic and rosemary",
        "A simple weeknight vegetable curry",
        "Baking sourdough bread from a starter",
        "Pan-seared salmon with lemon butter sauce",
        "Homemade chicken stock for soups",
        "Chocolate chip cookies that stay chewy",
    ],
    [
        "When to plant tomato seedlings outdoors",
        "Composting kitchen scraps in a backyard bin",
        "Pruning roses in late winter",
        "Keeping aphids off your vegetable beds",
        "Choosing perennials for a shady border",
        "How often to water container herbs",
        "Improving clay soil with organic matter",
        "Starting a raised vegetable garden",
    ],
    [
        "Understanding ownership and borrowing in Rust",
        "Writing async network services with Tokio",
        "Error handling with Result and the question mark operator",
        "Generic traits and lifetimes explained",
        "Profiling a slow binary with flamegraphs",
        "Cargo workspaces for multi-crate projects",
        "Safe concurrency with channels and mutexes",
        "Compiling Rust to WebAssembly for the browser",
    ],
];

pub fn community(i: usize) -> usize {
    (i / 2) % 4
}

pub const ARXIV_CATEGORIES: [&str; 6] = [
    "astro-ph.GA",
    "cs.CL",
    "q-bio.NC",
    "econ.GN",
    "cond-mat.mes-hall",
    "math.PR",
];

const ARXIV_TSV: &str = include_str!("data/arxiv_topics.tsv");

pub fn arxiv_graph() -> (Graph, Vec<NodeKey>, HashMap<NodeKey, usize>) {
    let mut graph = Graph::new();
    let mut keys = Vec::new();
    let mut topics = HashMap::new();
    for (row, line) in ARXIV_TSV.lines().skip(1).enumerate() {
        let mut fields = line.split('\t');
        let (Some(id), Some(title), Some(category)) = (fields.next(), fields.next(), fields.next())
        else {
            panic!("row {row}: three tab-separated fields");
        };
        let topic = ARXIV_CATEGORIES
            .iter()
            .position(|c| *c == category)
            .unwrap_or_else(|| panic!("row {row}: unknown category {category}"));
        let key = graph.add_node(
            format!("https://arxiv.org/abs/{id}"),
            PortablePoint::new(0.0, 0.0),
        );
        assert!(graph.set_node_title(key, title.to_string()));
        keys.push(key);
        topics.insert(key, topic);
    }
    assert_eq!(keys.len(), 900, "the corpus holds 900 titles");
    for topic in 0..ARXIV_CATEGORIES.len() {
        assert_eq!(topics.values().filter(|t| **t == topic).count(), 150);
    }
    (graph, keys, topics)
}

pub fn confusion(
    groups: &[(NodeKey, u32)],
    labels: &HashMap<NodeKey, usize>,
    label_count: usize,
    min_share: f64,
) -> Vec<(usize, Vec<usize>)> {
    let mut by: HashMap<u32, Vec<usize>> = HashMap::new();
    for (key, group) in groups {
        by.entry(*group).or_insert_with(|| vec![0; label_count])[labels[key]] += 1;
    }
    let floor = (groups.len() as f64 * min_share).ceil() as usize;
    let mut rows: Vec<(usize, Vec<usize>)> = by
        .into_values()
        .map(|counts| (counts.iter().sum(), counts))
        .filter(|(size, _)| *size >= floor)
        .collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    rows
}

pub fn topic_graph() -> (Graph, Vec<NodeKey>, HashMap<NodeKey, usize>) {
    let mut graph = Graph::new();
    let mut keys = Vec::new();
    for i in 0..32 {
        let key = graph.add_node(
            format!("https://{}.example/{i}", SITES[i % 4]),
            PortablePoint::new((i % 8) as f32 * 40.0, (i / 8) as f32 * 40.0),
        );
        assert!(graph.set_node_title(key, TITLES[i / 8][i % 8].to_string()));
        keys.push(key);
    }
    for c in 0..4 {
        let members: Vec<usize> = (0..32).filter(|&i| community(i) == c).collect();
        for k in 0..members.len() {
            let (a, b) = (members[k], members[(k + 1) % members.len()]);
            graph.assert_semantic_predicate(keys[a], keys[b], "links".to_string());
        }
        for (a, b) in [(0, 4), (1, 5), (2, 6), (3, 7)] {
            graph.assert_semantic_predicate(
                keys[members[a]],
                keys[members[b]],
                "links".to_string(),
            );
        }
    }
    for (a, b) in [(0, 2), (3, 5), (6, 12), (15, 1)] {
        graph.assert_semantic_predicate(keys[a], keys[b], "links".to_string());
    }
    let topics = keys.iter().enumerate().map(|(i, &k)| (k, i / 8)).collect();
    (graph, keys, topics)
}

pub fn purity(groups: &[(NodeKey, u32)], labels: &HashMap<NodeKey, usize>) -> f64 {
    let mut counts: HashMap<u32, HashMap<usize, usize>> = HashMap::new();
    for (key, group) in groups {
        *counts
            .entry(*group)
            .or_default()
            .entry(labels[key])
            .or_default() += 1;
    }
    let hits: usize = counts
        .values()
        .map(|by_label| by_label.values().copied().max().unwrap_or(0))
        .sum();
    hits as f64 / groups.len().max(1) as f64
}

pub fn inverse_purity(groups: &[(NodeKey, u32)], labels: &HashMap<NodeKey, usize>) -> f64 {
    let as_labels: HashMap<NodeKey, usize> =
        groups.iter().map(|(k, g)| (*k, *g as usize)).collect();
    let as_groups: Vec<(NodeKey, u32)> =
        groups.iter().map(|(k, _)| (*k, labels[k] as u32)).collect();
    purity(&as_groups, &as_labels)
}

pub fn shuffled(keys: &[NodeKey], labels: &HashMap<NodeKey, usize>) -> HashMap<NodeKey, usize> {
    let mut labels: Vec<usize> = keys.iter().map(|k| labels[k]).collect();
    let mut state: u64 = 0x5EED;
    for i in (1..labels.len()).rev() {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let j = (state >> 33) as usize % (i + 1);
        labels.swap(i, j);
    }
    keys.iter().copied().zip(labels).collect()
}

pub fn f_measure(groups: &[(NodeKey, u32)], labels: &HashMap<NodeKey, usize>) -> f64 {
    let (p, i) = (purity(groups, labels), inverse_purity(groups, labels));
    if p + i == 0.0 {
        0.0
    } else {
        2.0 * p * i / (p + i)
    }
}

pub fn partition(groups: &[(NodeKey, u32)]) -> Vec<Vec<NodeKey>> {
    let mut by: HashMap<u32, Vec<NodeKey>> = HashMap::new();
    for (key, group) in groups {
        by.entry(*group).or_default().push(*key);
    }
    let mut sets: Vec<Vec<NodeKey>> = by
        .into_values()
        .map(|mut members| {
            members.sort_by_key(|k| k.index());
            members
        })
        .collect();
    sets.sort_by_key(|members| members[0].index());
    sets
}
