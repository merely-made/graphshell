use super::*;

pub fn bridge_nodes(graph: &impl TopologyView, threshold: f32) -> BridgeNodes {
    let bridges = betweenness_importance(graph)
        .weights
        .into_iter()
        .filter(|&(_, w)| w >= threshold)
        .map(|(key, _)| key)
        .collect();
    BridgeNodes { bridges }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum BridgeMetric {
    #[default]
    Betweenness,
    Articulation,
}

impl BridgeMetric {
    pub fn as_code(self) -> &'static str {
        match self {
            BridgeMetric::Betweenness => "betweenness",
            BridgeMetric::Articulation => "articulation",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "articulation" => BridgeMetric::Articulation,
            _ => BridgeMetric::Betweenness,
        }
    }
}

pub fn bridges(graph: &impl TopologyView, metric: BridgeMetric, threshold: f32) -> BridgeNodes {
    match metric {
        BridgeMetric::Betweenness => bridge_nodes(graph, threshold),
        BridgeMetric::Articulation => articulation_points(graph),
    }
}

pub fn articulation_points(graph: &impl TopologyView) -> BridgeNodes {
    let nodes: Vec<NodeKey> = graph.node_keys().collect();
    let index: HashMap<NodeKey, usize> = nodes.iter().enumerate().map(|(i, &k)| (k, i)).collect();
    let n = nodes.len();
    let adj: Vec<Vec<usize>> = nodes
        .iter()
        .map(|&v| {
            let mut ns: Vec<usize> = graph
                .neighbors_undirected(v)
                .filter(|&w| w != v)
                .filter_map(|w| index.get(&w).copied())
                .collect();
            ns.sort_unstable();
            ns.dedup();
            ns
        })
        .collect();

    const UNVISITED: usize = usize::MAX;
    let mut disc = vec![UNVISITED; n];
    let mut low = vec![0usize; n];
    let mut is_ap = vec![false; n];
    let mut timer = 0usize;

    for s in 0..n {
        if disc[s] != UNVISITED {
            continue;
        }
        let mut root_children = 0usize;
        disc[s] = timer;
        low[s] = timer;
        timer += 1;
        let mut stack: Vec<(usize, usize, usize)> = vec![(s, UNVISITED, 0)];
        while let Some(&(u, parent, i)) = stack.last() {
            if i < adj[u].len() {
                stack.last_mut().expect("stack non-empty in this branch").2 += 1;
                let v = adj[u][i];
                if v == parent {
                    continue;
                }
                if disc[v] == UNVISITED {
                    disc[v] = timer;
                    low[v] = timer;
                    timer += 1;
                    if u == s {
                        root_children += 1;
                    }
                    stack.push((v, u, 0));
                } else {
                    low[u] = low[u].min(disc[v]);
                }
            } else {
                stack.pop();
                if parent != UNVISITED {
                    low[parent] = low[parent].min(low[u]);
                    if parent != s && low[u] >= disc[parent] {
                        is_ap[parent] = true;
                    }
                }
            }
        }
        if root_children > 1 {
            is_ap[s] = true;
        }
    }

    let bridges = (0..n).filter(|&i| is_ap[i]).map(|i| nodes[i]).collect();
    BridgeNodes { bridges }
}
