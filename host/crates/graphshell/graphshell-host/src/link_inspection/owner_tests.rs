// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0
    use super::*;
    use kernel::graph::apply::{GraphDelta, add_node, apply_graph_delta};
    use kernel::persistence_surface_edge::PersistedSurfaceEdge;
    use mere::model::PersistedSemanticStatement;
    use mere::model::{AssertionWithdrawal, GraphScope};

    fn graph() -> (Graph, Uuid, Uuid, Uuid) {
        let mut graph = Graph::new();
        let ids = [1, 2, 3].map(Uuid::from_u128);
        for (id, address) in ids.into_iter().zip([
            "https://owner-a.test/",
            "https://owner-b.test/",
            "https://owner-c.test/",
        ]) {
            add_node(&mut graph, Some(id), address.into(), Default::default());
        }
        (graph, ids[0], ids[1], ids[2])
    }

    fn edge(
        statement_id: &str,
        from: Uuid,
        to: Uuid,
        predicate: &str,
        withdrawn: bool,
    ) -> PersistedSurfaceEdge {
        PersistedSurfaceEdge::of(
            from.to_string(),
            to.to_string(),
            vec![PersistedSemanticStatement {
                statement_id: statement_id.into(),
                predicate: predicate.into(),
                label: Some(format!("note for {predicate}")),
                graph_scope: GraphScope::Custom("urn:scope:owner-test".into()),
                provenance_iri: Some("urn:asserter:owner-test".into()),
                first_asserted_ms: Some(10),
                asserted_at_ms: Some(11),
                withdrawn: withdrawn.then_some(AssertionWithdrawal {
                    at_ms: Some(12),
                    by: Some("urn:withdrawer:test".into()),
                }),
                basis: Default::default(),
            }],
            None,
        )
    }

    fn set_surface_edges(
        graph: &mut Graph,
        from: Uuid,
        to: Uuid,
        edges: Vec<PersistedSurfaceEdge>,
    ) -> kernel::graph::apply::GraphDeltaResult {
        apply_graph_delta(
            graph,
            GraphDelta::ReplaySetEdgesByIds {
                from_id: from,
                to_id: to,
                edges,
            },
        )
    }

    #[test]
    fn distinct_handles_in_antiparallel_buckets_resolve_by_exact_owner_without_mutation() {
        let (mut graph, a, b, _) = graph();
        set_surface_edges(
            &mut graph,
            a,
            b,
            vec![edge(
                "urn:assertion:forward",
                a,
                b,
                "urn:predicate:forward",
                false,
            )],
        );
        set_surface_edges(
            &mut graph,
            b,
            a,
            vec![edge(
                "urn:assertion:reverse",
                b,
                a,
                "urn:predicate:reverse",
                false,
            )],
        );
        let before = serde_json::to_value(graph.to_snapshot()).unwrap();

        let forward = inspect_statement_at_owner(
            &graph,
            "urn:assertion:forward",
            GraphStratum::Surface,
            a,
            b,
        )
        .unwrap();
        let reverse = inspect_statement_at_owner(
            &graph,
            "urn:assertion:reverse",
            GraphStratum::Surface,
            b,
            a,
        )
        .unwrap();

        assert_eq!((forward.owner.from.id, forward.owner.to.id), (a, b));
        assert_eq!(forward.statement.predicate, "urn:predicate:forward");
        assert_eq!((reverse.owner.from.id, reverse.owner.to.id), (b, a));
        assert_eq!(reverse.statement.predicate, "urn:predicate:reverse");
        assert_eq!(serde_json::to_value(graph.to_snapshot()).unwrap(), before);
    }

    #[test]
    fn owner_bound_lookup_rejects_wrong_owner_and_withdrawn_without_mutation() {
        let (mut graph, a, b, c) = graph();
        set_surface_edges(
            &mut graph,
            a,
            b,
            vec![edge(
                "urn:assertion:forward",
                a,
                b,
                "urn:predicate:forward",
                false,
            )],
        );
        set_surface_edges(
            &mut graph,
            b,
            a,
            vec![edge(
                "urn:assertion:reverse",
                b,
                a,
                "urn:predicate:reverse",
                true,
            )],
        );
        let before_lookup = serde_json::to_value(graph.to_snapshot()).unwrap();
        assert!(
            inspect_statement_at_owner(
                &graph,
                "urn:assertion:forward",
                GraphStratum::Surface,
                c,
                b,
            )
            .is_err()
        );
        assert!(
            inspect_statement_at_owner(
                &graph,
                "urn:assertion:reverse",
                GraphStratum::Surface,
                b,
                a,
            )
            .is_err()
        );
        assert_eq!(
            serde_json::to_value(graph.to_snapshot()).unwrap(),
            before_lookup
        );

        let before_collision = serde_json::to_value(graph.to_snapshot()).unwrap();
        assert!(matches!(
            set_surface_edges(
                &mut graph,
                b,
                a,
                vec![edge(
                    "urn:assertion:forward",
                    b,
                    a,
                    "urn:predicate:collision",
                    false,
                )],
            ),
            kernel::graph::apply::GraphDeltaResult::Refused(_)
        ));
        assert_eq!(
            serde_json::to_value(graph.to_snapshot()).unwrap(),
            before_collision
        );
        assert_eq!(
            inspect_statement_at_owner(
                &graph,
                "urn:assertion:forward",
                GraphStratum::Surface,
                a,
                b,
            )
            .unwrap()
            .statement
            .predicate,
            "urn:predicate:forward"
        );
    }
