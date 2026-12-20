use super::*;

pub fn structural_affinity(graph: &impl TopologyView, min_affinity: f32) -> AffinityScores {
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

    let mut shared: HashMap<(NodeKey, NodeKey), u32> = HashMap::new();
    for v in &nodes {
        let ns = &adj[v];
        for i in 0..ns.len() {
            for j in (i + 1)..ns.len() {
                *shared.entry((ns[i], ns[j])).or_insert(0) += 1;
            }
        }
    }

    let mut pairs: Vec<((NodeKey, NodeKey), f32)> = shared
        .into_iter()
        .filter_map(|((a, b), inter)| {
            let union = (adj[&a].len() + adj[&b].len()).saturating_sub(inter as usize);
            if union == 0 {
                return None;
            }
            let jaccard = inter as f32 / union as f32;
            (jaccard >= min_affinity).then_some(((a, b), jaccard))
        })
        .collect();
    pairs.sort_by(|(p1, _), (p2, _)| p1.cmp(p2));
    AffinityScores { pairs }
}
