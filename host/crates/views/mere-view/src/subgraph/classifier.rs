use std::collections::HashSet;

use incipit::forme::SubgraphKind;
use kernel::graph::Graph;

#[derive(Clone, Debug, PartialEq)]
pub struct ShapeRank {
    pub kind: SubgraphKind,
    pub fit: f32,
    pub label: String,
}

pub fn classify(n: usize, edges: &[(usize, usize)]) -> Vec<ShapeRank> {
    let mut deg = vec![0usize; n];
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut seen = HashSet::new();
    let mut m = 0usize;
    for &(a, b) in edges {
        if a == b || a >= n || b >= n {
            continue;
        }
        let key = if a < b { (a, b) } else { (b, a) };
        if !seen.insert(key) {
            continue;
        }
        deg[a] += 1;
        deg[b] += 1;
        adj[a].push(b);
        adj[b].push(a);
        m += 1;
    }
    let connected = is_connected(n, &adj);
    let max_deg = deg.iter().copied().max().unwrap_or(0);
    let deg1 = deg.iter().filter(|&&d| d == 1).count();

    let mut ranks: Vec<ShapeRank> = Vec::new();

    if connected && n >= 3 && m == n && deg.iter().all(|&d| d == 2) {
        ranks.push(rank(SubgraphKind::Loop, 1.0, format!("Loop · {n}")));
    }
    if n >= 3 && m == n - 1 && max_deg == n - 1 && deg1 == n - 1 {
        ranks.push(rank(
            SubgraphKind::Ego { radius: 1 },
            1.0,
            format!("Ego · hub + {}", n - 1),
        ));
    } else if n >= 4 && connected && m <= n && max_deg >= n - 2 {
        ranks.push(rank(
            SubgraphKind::Ego { radius: 1 },
            0.6,
            "Ego · near-hub".into(),
        ));
    }
    if connected && n >= 2 && m == n - 1 && max_deg <= 2 && deg1 == 2 {
        ranks.push(rank(SubgraphKind::Corridor, 1.0, format!("Corridor · {n}")));
    } else if connected && n >= 3 && max_deg <= 2 && m <= n {
        ranks.push(rank(
            SubgraphKind::Corridor,
            0.5,
            "Corridor · path-ish".into(),
        ));
    }
    if connected && n >= 2 {
        ranks.push(rank(
            SubgraphKind::Component,
            0.55,
            format!("Component · {n}"),
        ));
    }
    if !connected && n >= 2 {
        ranks.push(rank(SubgraphKind::Session, 0.7, format!("Loose · {n}")));
    }
    if ranks.is_empty() {
        ranks.push(rank(SubgraphKind::Session, 0.6, format!("Loose · {n}")));
    }
    ranks.sort_by(|a, b| {
        b.fit
            .partial_cmp(&a.fit)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    ranks
}

pub fn classify_selection(graph: &Graph, members: &[uuid::Uuid]) -> Vec<ShapeRank> {
    let mut index = std::collections::HashMap::new();
    for &m in members {
        if let Some((key, _)) = graph.get_node_by_id(m) {
            let next = index.len();
            index.entry(key).or_insert(next);
        }
    }
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for r in graph.relations() {
        if let (Some(&a), Some(&b)) = (index.get(&r.from), index.get(&r.to)) {
            if a != b {
                edges.push((a, b));
            }
        }
    }
    classify(index.len(), &edges)
}

fn rank(kind: SubgraphKind, fit: f32, label: String) -> ShapeRank {
    ShapeRank { kind, fit, label }
}

pub fn shape_kind_tag(kind: &SubgraphKind) -> String {
    match kind {
        SubgraphKind::Ego { radius } => format!("ego:{radius}"),
        SubgraphKind::Corridor => "corridor".into(),
        SubgraphKind::Component => "component".into(),
        SubgraphKind::Loop => "loop".into(),
        SubgraphKind::Frontier => "frontier".into(),
        SubgraphKind::Facet => "facet".into(),
        SubgraphKind::Session => "session".into(),
        SubgraphKind::Bridge => "bridge".into(),
        SubgraphKind::WorkbenchCorrespondence => "workbench-correspondence".into(),
        SubgraphKind::Sparql { .. } => "sparql".into(),
    }
}

pub fn shape_kind_from_tag(tag: &str) -> Option<SubgraphKind> {
    Some(match tag {
        "corridor" => SubgraphKind::Corridor,
        "component" => SubgraphKind::Component,
        "loop" => SubgraphKind::Loop,
        "frontier" => SubgraphKind::Frontier,
        "facet" => SubgraphKind::Facet,
        "session" => SubgraphKind::Session,
        "bridge" => SubgraphKind::Bridge,
        "workbench-correspondence" => SubgraphKind::WorkbenchCorrespondence,
        _ => {
            let radius = tag.strip_prefix("ego:")?.parse().ok()?;
            SubgraphKind::Ego { radius }
        },
    })
}

fn is_connected(n: usize, adj: &[Vec<usize>]) -> bool {
    if n <= 1 {
        return true;
    }
    let mut seen = vec![false; n];
    let mut stack = vec![0usize];
    seen[0] = true;
    let mut count = 1;
    while let Some(u) = stack.pop() {
        for &v in &adj[u] {
            if !seen[v] {
                seen[v] = true;
                count += 1;
                stack.push(v);
            }
        }
    }
    count == n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn top(n: usize, edges: &[(usize, usize)]) -> SubgraphKind {
        classify(n, edges).first().unwrap().kind.clone()
    }

    #[test]
    fn path_is_a_corridor() {
        assert_eq!(top(4, &[(0, 1), (1, 2), (2, 3)]), SubgraphKind::Corridor);
    }

    #[test]
    fn star_is_an_ego() {
        assert_eq!(
            top(4, &[(0, 1), (0, 2), (0, 3)]),
            SubgraphKind::Ego { radius: 1 }
        );
    }

    #[test]
    fn triangle_is_a_loop() {
        assert_eq!(top(3, &[(0, 1), (1, 2), (2, 0)]), SubgraphKind::Loop);
    }

    #[test]
    fn disconnected_is_loose_session() {
        assert_eq!(top(4, &[(0, 1), (2, 3)]), SubgraphKind::Session);
    }

    #[test]
    fn clique_is_a_component_not_an_ego() {
        assert_eq!(
            top(4, &[(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)]),
            SubgraphKind::Component
        );
    }

    #[test]
    fn two_connected_nodes_are_a_trivial_corridor() {
        assert_eq!(top(2, &[(0, 1)]), SubgraphKind::Corridor);
    }

    #[test]
    fn shape_kind_tags_round_trip_every_kind() {
        let kinds = [
            SubgraphKind::Ego { radius: 1 },
            SubgraphKind::Ego { radius: 2 },
            SubgraphKind::Corridor,
            SubgraphKind::Component,
            SubgraphKind::Loop,
            SubgraphKind::Frontier,
            SubgraphKind::Facet,
            SubgraphKind::Session,
            SubgraphKind::Bridge,
            SubgraphKind::WorkbenchCorrespondence,
        ];
        for kind in kinds {
            assert_eq!(
                shape_kind_from_tag(&shape_kind_tag(&kind)),
                Some(kind.clone()),
                "tag round-trip failed for {kind:?}",
            );
        }
        assert_eq!(shape_kind_from_tag("nonsense"), None);
        assert_eq!(shape_kind_from_tag("ego:x"), None);
    }
}
