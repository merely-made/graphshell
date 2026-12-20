use std::collections::{HashMap, VecDeque};
use std::time::UNIX_EPOCH;

use kernel::graph::{Graph, NodeKey};

pub fn radial_rings(graph: &Graph, focus: NodeKey) -> HashMap<NodeKey, u32> {
    let mut ring_of: HashMap<NodeKey, u32> = HashMap::new();
    if graph.get_node(focus).is_none() {
        return ring_of;
    }
    ring_of.insert(focus, 0);

    let mut queue: VecDeque<NodeKey> = VecDeque::from([focus]);
    while let Some(key) = queue.pop_front() {
        let next = ring_of[&key] + 1;
        for neighbour in graph.projected_neighbors(key) {
            if let std::collections::hash_map::Entry::Vacant(slot) = ring_of.entry(neighbour) {
                slot.insert(next);
                queue.push_back(neighbour);
            }
        }
    }
    ring_of
}

pub fn degree_weights(graph: &Graph) -> HashMap<NodeKey, f32> {
    graph
        .nodes()
        .map(|(key, _)| {
            let degree = graph
                .projected_neighbors(key)
                .filter(|neighbour| *neighbour != key)
                .count();
            (key, (degree + 1) as f32)
        })
        .collect()
}

pub fn spectral_coords(graph: &Graph, iterations: usize) -> HashMap<NodeKey, (f32, f32)> {
    let keys: Vec<NodeKey> = graph.nodes().map(|(key, _)| key).collect();
    if keys.is_empty() {
        return HashMap::new();
    }
    let adjacency = weighted_adjacency(graph, &keys);
    let vectors = smallest_laplacian_eigenvectors(&adjacency, 2, iterations);
    let coords: Vec<(f64, f64)> = (0..keys.len())
        .map(|index| (vectors[0][index], vectors[1][index]))
        .collect();

    let max_abs = coords
        .iter()
        .flat_map(|(x, y)| [x.abs(), y.abs()])
        .fold(0.0_f64, f64::max);
    if max_abs <= 1e-9 {
        return HashMap::new();
    }
    keys.iter()
        .zip(&coords)
        .map(|(key, (x, y))| (*key, ((x / max_abs) as f32, (y / max_abs) as f32)))
        .collect()
}

fn weighted_adjacency(graph: &Graph, keys: &[NodeKey]) -> Vec<Vec<(usize, f64)>> {
    let index: HashMap<NodeKey, usize> =
        keys.iter().enumerate().map(|(i, key)| (*key, i)).collect();
    let mut rows: Vec<HashMap<usize, f64>> = vec![HashMap::new(); keys.len()];
    for (i, key) in keys.iter().enumerate() {
        for neighbour in graph.projected_neighbors(*key) {
            if let Some(&j) = index.get(&neighbour)
                && i != j
            {
                *rows[i].entry(j).or_insert(0.0) += 1.0;
            }
        }
    }
    rows.into_iter()
        .map(|row| {
            let mut row: Vec<(usize, f64)> = row.into_iter().collect();
            row.sort_unstable_by_key(|(j, _)| *j);
            row
        })
        .collect()
}

fn smallest_laplacian_eigenvectors(
    adjacency: &[Vec<(usize, f64)>],
    count: usize,
    iterations: usize,
) -> Vec<Vec<f64>> {
    let n = adjacency.len();
    let degree: Vec<f64> = adjacency
        .iter()
        .map(|row| row.iter().map(|(_, weight)| weight).sum())
        .collect();
    let c = degree.iter().copied().fold(0.0_f64, f64::max) * 2.0;

    let mut found: Vec<Vec<f64>> = Vec::new();
    for eigen_index in 0..count {
        let mut vector: Vec<f64> = (0..n).map(|i| start_value(i, eigen_index, n)).collect();
        orthonormalize(&mut vector, &found);
        if c > 0.0 {
            for _ in 0..iterations {
                let mut next = vec![0.0; n];
                for i in 0..n {
                    let mut sum = (c - degree[i]) * vector[i];
                    for (j, weight) in &adjacency[i] {
                        sum += weight * vector[*j];
                    }
                    next[i] = sum;
                }
                vector = next;
                orthonormalize(&mut vector, &found);
            }
        }
        found.push(vector);
    }
    found
}

fn orthonormalize(vector: &mut [f64], found: &[Vec<f64>]) {
    let n = vector.len() as f64;
    let mean = vector.iter().sum::<f64>() / n;
    for value in vector.iter_mut() {
        *value -= mean;
    }
    for previous in found {
        let dot: f64 = vector.iter().zip(previous).map(|(a, b)| a * b).sum();
        for (value, component) in vector.iter_mut().zip(previous) {
            *value -= dot * component;
        }
    }
    let norm = vector.iter().map(|value| value * value).sum::<f64>().sqrt();
    if norm > 1e-12 {
        for value in vector.iter_mut() {
            *value /= norm;
        }
    }
}

fn start_value(i: usize, eigen_index: usize, n: usize) -> f64 {
    let t = i as f64 / n.max(1) as f64;
    libm::cos((eigen_index + 1) as f64 * std::f64::consts::PI * t)
}

pub fn enumeration_order(graph: &Graph) -> Vec<NodeKey> {
    graph.nodes().map(|(key, _)| key).collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recency {
    pub order: Vec<NodeKey>,
    pub values: HashMap<NodeKey, f32>,
}

pub fn recency(graph: &Graph) -> Recency {
    recency_facts(graph).summary
}

#[derive(Clone, Debug)]
pub(super) struct RecencyFacts {
    pub summary: Recency,
    #[cfg(feature = "canvas")]
    pub visits: HashMap<NodeKey, f64>,
}

pub(super) fn recency_facts(graph: &Graph) -> RecencyFacts {
    let mut order = enumeration_order(graph);
    order.sort_by_key(|key| {
        let node = graph
            .get_node(*key)
            .expect("node keys came from this graph");
        (
            std::cmp::Reverse(graph.node_last_visited(*key).unwrap_or(UNIX_EPOCH)),
            std::cmp::Reverse(node.id),
        )
    });
    let times: Vec<_> = order
        .iter()
        .copied()
        .map(|key| {
            let seconds = graph
                .node_last_visited(key)
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs_f64());
            (key, seconds)
        })
        .collect();
    let values = normalized_recency(&times);
    #[cfg(feature = "canvas")]
    let visits = times
        .into_iter()
        .filter_map(|(key, seconds)| Some((key, seconds?)))
        .collect();
    RecencyFacts {
        summary: Recency { order, values },
        #[cfg(feature = "canvas")]
        visits,
    }
}

fn normalized_recency(visits: &[(NodeKey, Option<f64>)]) -> HashMap<NodeKey, f32> {
    let times = || visits.iter().map(|&(key, time)| (key, time.unwrap_or(0.0)));
    let minimum = times().map(|(_, time)| time).fold(f64::INFINITY, f64::min);
    let maximum = times()
        .map(|(_, time)| time)
        .fold(f64::NEG_INFINITY, f64::max);
    let span = maximum - minimum;
    times()
        .map(|(key, time)| {
            let value = if span.is_finite() && span > f64::EPSILON {
                ((time - minimum) / span) as f32
            } else {
                1.0
            };
            (key, value)
        })
        .collect()
}
