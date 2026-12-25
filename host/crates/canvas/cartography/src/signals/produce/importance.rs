use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum ImportanceMetric {
    #[default]
    Degree,
    Betweenness,
}

impl ImportanceMetric {
    pub fn as_code(self) -> &'static str {
        match self {
            ImportanceMetric::Degree => "degree",
            ImportanceMetric::Betweenness => "betweenness",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "betweenness" => ImportanceMetric::Betweenness,
            _ => ImportanceMetric::Degree,
        }
    }
}

pub fn importance(graph: &impl TopologyView, metric: ImportanceMetric) -> ImportanceWeights {
    match metric {
        ImportanceMetric::Degree => degree_importance(graph),
        ImportanceMetric::Betweenness => betweenness_importance(graph),
    }
}
pub fn degree_importance(graph: &impl TopologyView) -> ImportanceWeights {
    let degrees: Vec<(NodeKey, f32)> = graph
        .node_keys()
        .map(|key| (key, graph.neighbors_undirected(key).count() as f32))
        .collect();
    let max = degrees.iter().fold(0.0_f32, |m, &(_, d)| m.max(d));
    let weights = degrees
        .into_iter()
        .map(|(key, d)| (key, if max > 0.0 { d / max } else { 0.0 }))
        .collect();
    ImportanceWeights { weights }
}

pub fn betweenness_importance(graph: &impl TopologyView) -> ImportanceWeights {
    let nodes: Vec<NodeKey> = graph.node_keys().collect();
    let adj: HashMap<NodeKey, Vec<NodeKey>> = nodes
        .iter()
        .map(|&v| {
            let mut ns: Vec<NodeKey> = graph.neighbors_undirected(v).filter(|&w| w != v).collect();
            ns.sort();
            ns.dedup();
            (v, ns)
        })
        .collect();

    let mut bc: HashMap<NodeKey, f64> = nodes.iter().map(|&v| (v, 0.0)).collect();

    for &s in &nodes {
        let mut stack: Vec<NodeKey> = Vec::new();
        let mut pred: HashMap<NodeKey, Vec<NodeKey>> = HashMap::new();
        let mut sigma: HashMap<NodeKey, f64> = nodes.iter().map(|&v| (v, 0.0)).collect();
        let mut dist: HashMap<NodeKey, i64> = nodes.iter().map(|&v| (v, -1)).collect();
        sigma.insert(s, 1.0);
        dist.insert(s, 0);
        let mut queue: VecDeque<NodeKey> = VecDeque::new();
        queue.push_back(s);
        while let Some(v) = queue.pop_front() {
            stack.push(v);
            for &w in &adj[&v] {
                if dist[&w] < 0 {
                    queue.push_back(w);
                    dist.insert(w, dist[&v] + 1);
                }
                if dist[&w] == dist[&v] + 1 {
                    *sigma.get_mut(&w).expect("sigma seeded for all nodes") += sigma[&v];
                    pred.entry(w).or_default().push(v);
                }
            }
        }
        let mut delta: HashMap<NodeKey, f64> = nodes.iter().map(|&v| (v, 0.0)).collect();
        while let Some(w) = stack.pop() {
            if let Some(ps) = pred.get(&w) {
                for &v in ps {
                    let contribution = (sigma[&v] / sigma[&w]) * (1.0 + delta[&w]);
                    *delta.get_mut(&v).expect("delta seeded for all nodes") += contribution;
                }
            }
            if w != s {
                *bc.get_mut(&w).expect("bc seeded for all nodes") += delta[&w];
            }
        }
    }
    for value in bc.values_mut() {
        *value /= 2.0;
    }
    let max = bc.values().copied().fold(0.0_f64, f64::max);
    let weights = bc
        .into_iter()
        .map(|(key, b)| (key, if max > 0.0 { (b / max) as f32 } else { 0.0 }))
        .collect();
    ImportanceWeights { weights }
}
