use super::*;

#[test]
fn community_cache_fills_and_invalidates_on_topology_change() {
    let mut graph = Graph::new();
    let n: Vec<NodeKey> = (0..6)
        .map(|i| {
            graph.add_node(
                format!("https://{i}.example"),
                PortablePoint::new(i as f32, 0.0),
            )
        })
        .collect();
    for &(a, b) in &[(0, 1), (1, 2), (2, 0), (3, 4), (4, 5), (5, 3), (2, 3)] {
        graph.assert_semantic_predicate(n[a], n[b], "links".to_string());
    }
    let mut canvas = Canvas::with_graph(graph);

    assert!(canvas.community().is_none(), "no partition computed yet");
    canvas.refresh_community_cache("phyllotaxis.default");
    assert!(
        canvas.community().is_none(),
        "a non-cluster strategy does not compute community"
    );

    canvas.refresh_community_cache("kanban.community");
    assert_eq!(
        canvas.community().unwrap().clusters.len(),
        2,
        "two triangles => two communities"
    );

    canvas.ingest_graph(|g| {
        let extra = g.add_node(
            "https://6.example".to_string(),
            PortablePoint::new(6.0, 0.0),
        );
        let a = g.get_node_by_url("https://0.example").unwrap().0;
        g.assert_semantic_predicate(a, extra, "links".to_string());
        true
    });
    canvas.refresh_community_cache("kanban.community");
    let total_members: usize = canvas
        .community()
        .unwrap()
        .clusters
        .iter()
        .map(|c| c.members.len())
        .sum();
    assert_eq!(
        total_members, 7,
        "the new node joined the recomputed partition"
    );
}

#[test]
fn cluster_by_affinity_installs_and_clears_the_affinity_force() {
    let mut graph = Graph::new();
    let n: Vec<NodeKey> = (0..6)
        .map(|i| {
            graph.add_node(
                format!("https://{i}.example"),
                PortablePoint::new(i as f32, 0.0),
            )
        })
        .collect();
    for &(a, b) in &[(0, 1), (1, 2), (2, 0), (3, 4), (4, 5), (5, 3), (2, 3)] {
        graph.assert_semantic_predicate(n[a], n[b], "links".to_string());
    }
    let mut canvas = Canvas::with_graph(graph);

    let _ = canvas.frame(800, 600);
    assert_eq!(canvas.affinity_pair_count(), 0, "off => no affinity force");

    canvas.set_cluster_by_affinity(true);
    assert!(canvas.cluster_by_affinity(), "the toggle reads on");
    let _ = canvas.frame(800, 600);
    assert!(
        canvas.affinity_pair_count() > 0,
        "the affinity force is installed with the signal's pairs"
    );

    canvas.set_cluster_by_affinity(false);
    let _ = canvas.frame(800, 600);
    assert_eq!(
        canvas.affinity_pair_count(),
        0,
        "off => the force is cleared"
    );
}

#[test]
fn content_affinity_supersedes_structural_and_reverts() {
    let mut graph = Graph::new();
    let n: Vec<NodeKey> = (0..6)
        .map(|i| {
            graph.add_node(
                format!("https://{i}.example"),
                PortablePoint::new(i as f32, 0.0),
            )
        })
        .collect();
    for &(a, b) in &[(0, 1), (1, 2), (2, 0), (3, 4), (4, 5), (5, 3), (2, 3)] {
        graph.assert_semantic_predicate(n[a], n[b], "links".to_string());
    }
    let mut canvas = Canvas::with_graph(graph);
    canvas.set_affinity_blend(AffinityBlend::ContentOnly);
    canvas.set_cluster_by_affinity(true);
    let _ = canvas.frame(800, 600);
    let structural = canvas.affinity_pair_count();
    assert!(
        structural >= 2,
        "the structural signal installs several pairs, got {structural}"
    );

    canvas.set_content_affinity(Some(vec![(n[0], n[3], 0.9)]));
    assert!(canvas.has_content_affinity(), "content is now the source");
    let _ = canvas.frame(800, 600);
    assert_eq!(
        canvas.affinity_pair_count(),
        1,
        "content (1 pair) supersedes structural ({structural} pairs)"
    );

    canvas.set_content_affinity(None);
    assert!(
        !canvas.has_content_affinity(),
        "back to the structural source"
    );
    let _ = canvas.frame(800, 600);
    assert_eq!(
        canvas.affinity_pair_count(),
        structural,
        "clearing content reverts to the structural signal"
    );
}

#[test]
fn empty_content_affinity_is_authoritative_but_inert() {
    let mut graph = Graph::new();
    let n: Vec<NodeKey> = (0..3)
        .map(|i| {
            graph.add_node(
                format!("https://{i}.example"),
                PortablePoint::new(i as f32, 0.0),
            )
        })
        .collect();
    for &(a, b) in &[(0, 1), (1, 2), (2, 0)] {
        graph.assert_semantic_predicate(n[a], n[b], "links".to_string());
    }
    let mut canvas = Canvas::with_graph(graph);
    canvas.set_affinity_blend(AffinityBlend::ContentOnly);
    canvas.set_cluster_by_affinity(true);
    let _ = canvas.frame(800, 600);
    assert!(
        canvas.affinity_pair_count() > 0,
        "the structural triangle installs pairs"
    );

    canvas.set_content_affinity(Some(Vec::new()));
    let _ = canvas.frame(800, 600);
    assert_eq!(
        canvas.affinity_pair_count(),
        0,
        "empty content clears the force — no structural fallback"
    );
}

#[test]
fn content_affinity_reinstalls_after_a_toggle_cycle() {
    let mut graph = Graph::new();
    let a = graph.add_node(
        "https://a.example".to_string(),
        PortablePoint::new(0.0, 0.0),
    );
    let b = graph.add_node(
        "https://b.example".to_string(),
        PortablePoint::new(1.0, 0.0),
    );
    let mut canvas = Canvas::with_graph(graph);
    canvas.set_content_affinity(Some(vec![(a, b, 0.8)]));
    canvas.set_cluster_by_affinity(true);
    let _ = canvas.frame(800, 600);
    assert_eq!(
        canvas.affinity_pair_count(),
        1,
        "content installed on enable"
    );

    canvas.set_cluster_by_affinity(false);
    let _ = canvas.frame(800, 600);
    assert_eq!(
        canvas.affinity_pair_count(),
        0,
        "toggle off clears the force"
    );

    canvas.set_cluster_by_affinity(true);
    let _ = canvas.frame(800, 600);
    assert_eq!(
        canvas.affinity_pair_count(),
        1,
        "toggle back on reinstalls the persisted content signal"
    );
}

#[test]
fn blend_unions_structural_and_content_pairs() {
    let mut graph = Graph::new();
    let n: Vec<NodeKey> = (0..4)
        .map(|i| {
            graph.add_node(
                format!("https://{i}.example"),
                PortablePoint::new(i as f32, 0.0),
            )
        })
        .collect();
    for &(a, b) in &[(0, 1), (1, 2), (2, 0)] {
        graph.assert_semantic_predicate(n[a], n[b], "links".to_string());
    }
    let mut canvas = Canvas::with_graph(graph);
    assert_eq!(
        canvas.affinity_blend(),
        AffinityBlend::Blend,
        "Blend is the default"
    );
    canvas.set_cluster_by_affinity(true);

    let _ = canvas.frame(800, 600);
    let structural = canvas.affinity_pair_count();
    assert!(
        structural >= 3,
        "the triangle's structural pairs, got {structural}"
    );

    canvas.set_content_affinity(Some(vec![(n[3], n[0], 0.9)]));
    let _ = canvas.frame(800, 600);
    assert_eq!(
        canvas.affinity_pair_count(),
        structural + 1,
        "Blend unions the structural pairs with the new content pair"
    );
}

#[test]
fn blend_affinity_pairs_noisy_ors_shared_weights() {
    let mut graph = Graph::new();
    let a = graph.add_node(
        "https://a.example".to_string(),
        PortablePoint::new(0.0, 0.0),
    );
    let b = graph.add_node(
        "https://b.example".to_string(),
        PortablePoint::new(1.0, 0.0),
    );
    let c = graph.add_node(
        "https://c.example".to_string(),
        PortablePoint::new(2.0, 0.0),
    );
    let structural = crate::signals::AffinityScores {
        pairs: vec![((a, b), 0.8)],
    };
    let content = vec![(a, b, 0.8), (a, c, 0.5)];
    let blended = blend_affinity_pairs(Some(&structural), Some(&content));
    let weight = |x: NodeKey, y: NodeKey| {
        blended
            .iter()
            .find(|&&(p, q, _)| (p == x && q == y) || (p == y && q == x))
            .map(|&(_, _, w)| w)
    };
    let ab = weight(a, b).expect("a-b present");
    assert!(
        (ab - 0.96).abs() < 1e-5,
        "noisy-or 0.8,0.8 -> 0.96, got {ab}"
    );
    let ac = weight(a, c).expect("a-c present");
    assert!(
        (ac - 0.5).abs() < 1e-5,
        "content-only pair passes through, got {ac}"
    );
    assert_eq!(blended.len(), 2, "two distinct unordered pairs");
}

#[test]
fn affinity_force_refreshes_on_a_topology_change() {
    let mut graph = Graph::new();
    for i in 0..3 {
        graph.add_node(
            format!("https://{i}.example"),
            PortablePoint::new(i as f32, 0.0),
        );
    }
    let mut canvas = Canvas::with_graph(graph);
    canvas.set_cluster_by_affinity(true);
    let _ = canvas.frame(800, 600);
    assert_eq!(
        canvas.affinity_pair_count(),
        0,
        "an edgeless graph has no affinity pairs"
    );

    canvas.ingest_graph(|g| {
        let a = g.get_node_by_url("https://0.example").unwrap().0;
        let b = g.get_node_by_url("https://1.example").unwrap().0;
        let c = g.get_node_by_url("https://2.example").unwrap().0;
        g.assert_semantic_predicate(a, b, "links".to_string());
        g.assert_semantic_predicate(b, c, "links".to_string());
        g.assert_semantic_predicate(c, a, "links".to_string());
        true
    });
    let _ = canvas.frame(800, 600);
    assert_eq!(
        canvas.affinity_pair_count(),
        3,
        "the triangle's three pairs refresh into the live force"
    );
}
