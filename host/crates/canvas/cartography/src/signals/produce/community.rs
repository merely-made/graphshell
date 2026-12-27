use super::*;

#[derive(Clone, Debug)]
pub struct CommunitySnapshot {
    nodes: Vec<NodeKey>,
    adjacency: Vec<Vec<(usize, f64)>>,
}

impl CommunitySnapshot {
    pub fn from_graph(graph: &impl TopologyView) -> Self {
        let nodes: Vec<NodeKey> = graph.node_keys().collect();
        let index: HashMap<NodeKey, usize> =
            nodes.iter().enumerate().map(|(i, &k)| (k, i)).collect();
        let mut adj: Vec<HashMap<usize, f64>> = vec![HashMap::new(); nodes.len()];
        for (i, &node) in nodes.iter().enumerate() {
            for nb in graph.neighbors_undirected(node) {
                if let Some(&j) = index.get(&nb) {
                    if i != j {
                        *adj[i].entry(j).or_insert(0.0) += 1.0;
                    }
                }
            }
        }
        let adjacency = adj
            .into_iter()
            .map(|row| {
                let mut row: Vec<(usize, f64)> = row.into_iter().collect();
                row.sort_unstable_by_key(|&(j, _)| j);
                row
            })
            .collect();
        Self { nodes, adjacency }
    }

    pub fn from_weighted_pairs(nodes: Vec<NodeKey>, pairs: &[(NodeKey, NodeKey, f32)]) -> Self {
        let index: HashMap<NodeKey, usize> =
            nodes.iter().enumerate().map(|(i, &k)| (k, i)).collect();
        let mut adj: Vec<HashMap<usize, f64>> = vec![HashMap::new(); nodes.len()];
        for &(a, b, w) in pairs {
            let (Some(&i), Some(&j)) = (index.get(&a), index.get(&b)) else {
                continue;
            };
            if i == j || w <= 0.0 {
                continue;
            }
            *adj[i].entry(j).or_insert(0.0) += f64::from(w);
            *adj[j].entry(i).or_insert(0.0) += f64::from(w);
        }
        let adjacency = adj
            .into_iter()
            .map(|row| {
                let mut row: Vec<(usize, f64)> = row.into_iter().collect();
                row.sort_unstable_by_key(|&(j, _)| j);
                row
            })
            .collect();
        Self { nodes, adjacency }
    }
}

fn louvain_local_moving(
    adj: &[Vec<(usize, f64)>],
    self_loops: &[f64],
    resolution: f64,
) -> Vec<usize> {
    let n = adj.len();
    let k: Vec<f64> = (0..n)
        .map(|i| adj[i].iter().map(|&(_, w)| w).sum::<f64>() + 2.0 * self_loops[i])
        .collect();
    let two_m: f64 = k.iter().sum();
    if two_m == 0.0 {
        return (0..n).collect();
    }
    let mut comm: Vec<usize> = (0..n).collect();
    let mut sigma_tot: Vec<f64> = k.clone();
    loop {
        let mut moved = false;
        for i in 0..n {
            let ci = comm[i];
            let ki = k[i];
            sigma_tot[ci] -= ki;
            let mut neigh_w: HashMap<usize, f64> = HashMap::new();
            for &(j, w) in &adj[i] {
                if j != i {
                    *neigh_w.entry(comm[j]).or_insert(0.0) += w;
                }
            }
            let mut candidates: Vec<usize> = neigh_w.keys().copied().collect();
            candidates.sort_unstable();
            let mut best_c = ci;
            let mut best_gain =
                neigh_w.get(&ci).copied().unwrap_or(0.0) - resolution * sigma_tot[ci] * ki / two_m;
            for &c in &candidates {
                let gain = neigh_w[&c] - resolution * sigma_tot[c] * ki / two_m;
                if gain > best_gain {
                    best_gain = gain;
                    best_c = c;
                }
            }
            comm[i] = best_c;
            sigma_tot[best_c] += ki;
            if best_c != ci {
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    comm
}

fn compact_communities(comm: &[usize]) -> (Vec<usize>, usize) {
    let mut remap: HashMap<usize, usize> = HashMap::new();
    let compact: Vec<usize> = comm
        .iter()
        .map(|&c| {
            let next = remap.len();
            *remap.entry(c).or_insert(next)
        })
        .collect();
    (compact, remap.len())
}

fn louvain_aggregate(
    adj: &[Vec<(usize, f64)>],
    self_loops: &[f64],
    comm: &[usize],
    num_comms: usize,
) -> (Vec<Vec<(usize, f64)>>, Vec<f64>) {
    let mut new_adj: Vec<HashMap<usize, f64>> = vec![HashMap::new(); num_comms];
    let mut new_self = vec![0.0_f64; num_comms];
    for (i, &w) in self_loops.iter().enumerate() {
        new_self[comm[i]] += w;
    }
    for (i, row) in adj.iter().enumerate() {
        let ci = comm[i];
        for &(j, w) in row {
            let cj = comm[j];
            if ci == cj {
                new_self[ci] += w / 2.0;
            } else {
                *new_adj[ci].entry(cj).or_insert(0.0) += w;
            }
        }
    }
    let new_adj = new_adj
        .into_iter()
        .map(|row| {
            let mut row: Vec<(usize, f64)> = row.into_iter().collect();
            row.sort_unstable_by_key(|&(j, _)| j);
            row
        })
        .collect();
    (new_adj, new_self)
}

pub fn community_louvain_on_snapshot(snapshot: &CommunitySnapshot) -> ClusterSet {
    community_louvain_on_snapshot_at(snapshot, 1.0)
}

pub fn community_louvain_on_snapshot_at(
    snapshot: &CommunitySnapshot,
    resolution: f64,
) -> ClusterSet {
    #[cfg(test)]
    LOUVAIN_RUNS.with(|runs| runs.set(runs.get() + 1));
    let nodes = &snapshot.nodes;
    let n = nodes.len();
    if n == 0 {
        return ClusterSet::default();
    }
    let total_weight: f64 = snapshot
        .adjacency
        .iter()
        .map(|row| row.iter().map(|&(_, w)| w).sum::<f64>())
        .sum();
    if total_weight == 0.0 {
        return ClusterSet {
            clusters: nodes
                .iter()
                .enumerate()
                .map(|(i, &key)| Cluster {
                    id: format!("c{i}"),
                    label: None,
                    members: vec![key],
                    confidence: 1.0,
                })
                .collect(),
        };
    }

    let mut adj: Vec<Vec<(usize, f64)>> = snapshot.adjacency.clone();
    let mut self_loops: Vec<f64> = vec![0.0; n];
    let mut super_of: Vec<usize> = (0..n).collect();

    loop {
        let comm = louvain_local_moving(&adj, &self_loops, resolution);
        let (compact, num_comms) = compact_communities(&comm);
        for s in super_of.iter_mut() {
            *s = compact[*s];
        }
        if num_comms == adj.len() || num_comms == 1 {
            break;
        }
        let (new_adj, new_self) = louvain_aggregate(&adj, &self_loops, &compact, num_comms);
        adj = new_adj;
        self_loops = new_self;
    }

    let final_num = super_of.iter().copied().max().map_or(0, |m| m + 1);
    let mut members: Vec<Vec<NodeKey>> = vec![Vec::new(); final_num];
    for (orig, &sup) in super_of.iter().enumerate() {
        members[sup].push(nodes[orig]);
    }
    ClusterSet {
        clusters: members
            .into_iter()
            .enumerate()
            .map(|(i, m)| Cluster {
                id: format!("c{i}"),
                label: None,
                members: m,
                confidence: 1.0,
            })
            .collect(),
    }
}

#[cfg(test)]
thread_local! {
    static LOUVAIN_RUNS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn louvain_runs_on_this_thread() -> u64 {
    LOUVAIN_RUNS.with(std::cell::Cell::get)
}

pub fn community_louvain(graph: &impl TopologyView) -> ClusterSet {
    community_louvain_on_snapshot(&CommunitySnapshot::from_graph(graph))
}
