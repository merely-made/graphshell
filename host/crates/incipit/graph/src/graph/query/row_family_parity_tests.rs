use super::*;
use crate::graph::{NavigationTrigger, RelationRef};
use euclid::default::Point2D;
use mere::profile::intern::TermId;
use std::collections::BTreeSet;

fn rows(from: NodeKey, to: NodeKey, relation: RelationRef<'_>) -> Vec<RelationView> {
    relation_rows(
        from,
        to,
        relation.payload(),
        relation.traversal_data().is_some(),
    )
}

fn row_families(
    g: &Graph,
) -> Vec<(
    RelationKey,
    NodeKey,
    NodeKey,
    BTreeSet<TermId>,
    BTreeSet<TermId>,
)> {
    g.nodes()
        .flat_map(|(from, _)| {
            g.projected_outgoing_relations(from)
                .map(move |(to, key, payload)| {
                    let rows = rows(from, to, payload);
                    let from_rows: BTreeSet<TermId> =
                        rows.iter().map(|r| r.kind.family()).collect();
                    (key, from, to, payload.families(), from_rows)
                })
        })
        .collect()
}

#[test]
fn families_equal_row_families_for_every_edge_shape() {
    let mut g = Graph::new();
    let mut node =
        |g: &mut Graph, i: usize| g.add_node(format!("https://n{i}"), Point2D::new(i as f32, 0.0));
    let hub = node(&mut g, 0);
    let open = node(&mut g, 1);
    let hyper = node(&mut g, 2);
    let trav = node(&mut g, 3);
    let cont = node(&mut g, 4);
    let arr = node(&mut g, 5);
    let imp = node(&mut g, 6);
    let prov = node(&mut g, 7);
    let mixed = node(&mut g, 8);
    let sem = || crate::graph::RelationClaim::of(mere::profile::core::ids::REL_HYPERLINK);

    let open_key = g
        .assert_semantic_predicate(hub, open, "https://schema.org/citation".to_string())
        .expect("open-predicate edge");
    g.assert_relation(hub, hyper, sem());
    assert!(g.append_traversal(hub, trav, NavigationTrigger::LinkClick, Some(1)));
    g.assert_relation(
        hub,
        cont,
        crate::graph::RelationClaim::of(
            mere::profile::core::ids::REL_CONTAINMENT_COLLECTION_MEMBER,
        ),
    );
    g.assert_relation(
        hub,
        arr,
        crate::graph::RelationClaim::of(crate::workspace::ids::REL_ARRANGEMENT_FRAME_MEMBER),
    );
    g.assert_relation(
        hub,
        imp,
        crate::graph::RelationClaim::of(mere::profile::core::ids::REL_IMPORTED_BOOKMARK_FOLDER),
    );
    g.assert_relation(
        hub,
        prov,
        crate::graph::RelationClaim::of(mere::profile::core::ids::REL_PROVENANCE_CLIPPED_FROM),
    );
    g.assert_surface_relation_as(hub, mixed, sem(), g.write_author().asserter_iri(), None);
    g.assert_surface_semantic_statement(
        hub,
        mixed,
        crate::graph::SemanticStatementSpec {
            predicate: "https://example.org/related".into(),
            ..Default::default()
        },
    );
    assert!(g.append_traversal(hub, mixed, NavigationTrigger::Back, Some(2)));

    let open_rows = rows(hub, open, g.get_relation(open_key).unwrap());
    assert_eq!(
        open_rows
            .iter()
            .map(|r| r.kind.is_open())
            .collect::<Vec<_>>(),
        vec![true]
    );

    for (_, from, to, families, from_rows) in row_families(&g) {
        assert_eq!(families, from_rows, "live edge {from:?}->{to:?}");
    }

    let mut snapshot = g.to_snapshot();
    let mut stripped = 0;
    for edge in &mut snapshot.edges {
        if let Some(t) = edge.traversal.as_mut() {
            t.traversals.clear();
            t.metrics = Default::default();
            stripped += 1;
        }
    }
    assert_eq!(stripped, 2, "the traversal-only edge and the mixed edge");
    let restored = Graph::from_snapshot(&snapshot);
    let mut saw_event_free_traversal = 0;
    let mut saw_open_predicate = 0;
    for (key, from, to, families, from_rows) in row_families(&restored) {
        assert_eq!(families, from_rows, "restored edge {from:?}->{to:?}");
        let payload = restored.get_relation(key).unwrap();
        if families.contains(&crate::workspace::ids::FAMILY_TRAVERSAL) {
            assert!(payload.traversals().is_empty());
            assert_eq!(payload.metrics().total_navigations, 0);
            saw_event_free_traversal += 1;
        }
        saw_open_predicate += rows(from, to, payload)
            .iter()
            .filter(|r| r.kind.is_open())
            .count();
    }
    assert_eq!(
        saw_event_free_traversal, 2,
        "traversal-only and mixed edges"
    );
    assert_eq!(saw_open_predicate, 2, "open-predicate-only and mixed edges");
}

#[test]
fn an_open_predicate_row_counts_in_the_semantic_family() {
    let kind = crate::graph::RelationTerm::predicate("https://schema.org/citation");
    assert!(kind.is_open());
    assert_eq!(kind.family(), mere::profile::core::ids::FAMILY_SEMANTIC);
    assert_eq!(
        kind.selector(),
        mere::model::RelationSelector::family(mere::profile::core::ids::FAMILY_SEMANTIC)
    );
}
