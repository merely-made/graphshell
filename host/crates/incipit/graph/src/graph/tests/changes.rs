use super::*;
use crate::graph::fixtures::GraphFixtures;
use crate::graph::{RelationClaim, RelationSelector};
use euclid::default::Point2D;
use mere::profile::core::ids::{REL_CITES, REL_HYPERLINK};

fn pages(graph: &mut Graph, count: usize) -> Vec<NodeKey> {
    (0..count)
        .map(|at| graph.add_node(format!("https://{at}.example/"), Point2D::zero()))
        .collect()
}

#[test]
fn a_reader_learns_which_pages_and_links_moved() {
    let mut graph = Graph::new();
    let page = pages(&mut graph, 4);
    let held = graph.structural_input_key();
    assert!(graph.changes_since(held).unwrap().is_empty());

    graph.assert_relation(page[2], page[1], RelationClaim::of(REL_HYPERLINK));
    let added = graph.add_node("https://new.example/".into(), Point2D::zero());
    graph.assert_relation(page[0], added, RelationClaim::of(REL_CITES));
    let changes = graph.changes_since(held).unwrap();
    assert!(changes.pages.contains(&added));
    assert!(changes.pairs.contains(&(page[1], page[2])));
    assert!(changes.pairs.contains(&(page[0], added)));
    assert!(!changes.touched().contains(&page[3]));

    let held = graph.structural_input_key();
    let cites = RelationSelector::Predicate(mere::profile::core::iri(REL_CITES).into());
    assert_eq!(graph.retract_relations(page[0], added, cites), 1);
    assert_eq!(
        graph.changes_since(held).unwrap().pairs,
        [(page[0], added)]
    );
    let held = graph.structural_input_key();
    assert!(graph.remove_node(page[1]));
    let changes = graph.changes_since(held).unwrap();
    assert_eq!(changes.pages, [page[1]]);
    assert_eq!(changes.pairs, [(page[1], page[2])]);
}

#[test]
fn each_input_reports_its_own_pages() {
    let mut graph = Graph::new();
    let page = pages(&mut graph, 3);
    let [content, groups, visits, described] = [
        graph.content_input_key(),
        graph.url_grouping_input_key(),
        graph.visit_input_key(),
        graph.description_input_key(),
    ];
    assert!(graph.set_node_title(page[0], "Saturn".into()));
    graph.update_node_url(page[1], "https://moved.example/".into());
    assert!(graph.set_node_last_visited_at_ms(page[2], 1_000));
    assert!(graph.set_node_mime_hint(page[0], Some("text/turtle".into())));
    let pages_of = |held| graph.changes_since(held).unwrap().pages;
    assert_eq!(pages_of(content), [page[0], page[1]]);
    assert_eq!(pages_of(groups), [page[1]]);
    assert_eq!(pages_of(visits), [page[2]]);
    assert_eq!(pages_of(described), [page[0]]);
}

#[test]
fn a_reader_from_another_history_reads_everything_again() {
    let mut graph = Graph::new();
    let page = pages(&mut graph, 3);
    let shared = graph.structural_input_key();
    let mut fork = graph.clone();
    fork.assert_relation(page[0], page[1], RelationClaim::of(REL_HYPERLINK));
    let forked = fork.structural_input_key();
    fork.assert_relation(page[1], page[2], RelationClaim::of(REL_HYPERLINK));
    graph.assert_relation(page[0], page[2], RelationClaim::of(REL_HYPERLINK));

    assert!(graph.changes_since(forked).is_none());
    assert!(fork.changes_since(graph.structural_input_key()).is_none());
    assert_eq!(fork.changes_since(shared).unwrap().pairs.len(), 2);
    assert!(
        graph
            .changes_since(Graph::new().structural_input_key())
            .is_none()
    );
    let restored = Graph::from_snapshot(&graph.to_snapshot());
    assert!(restored.changes_since(shared).is_none());
}

#[test]
fn an_unnamed_change_and_a_full_log_ask_for_a_whole_read() {
    let mut graph = Graph::new();
    let page = pages(&mut graph, 2);
    let held = graph.structural_input_key();
    graph.bump_revision();
    assert!(graph.changes_since(held).is_none());
    let held = graph.structural_input_key();
    assert!(graph.changes_since(held).unwrap().is_empty());

    for _ in 0..KEPT {
        graph.links_changed([(page[0], page[1])]);
    }
    assert_eq!(graph.changes_since(held).unwrap().pairs.len(), 1);
    graph.links_changed([(page[0], page[1])]);
    assert!(graph.changes_since(held).is_none());

    let held = graph.structural_input_key();
    graph.links_changed([]);
    assert!(graph.changes_since(held).unwrap().is_empty());
    let last = graph.structural_input_key();
    graph.links_changed(vec![(page[0], page[1]); KEPT + 5]);
    assert!(graph.changes_since(held).is_none());
    assert!(graph.changes_since(last).is_none());
    assert!(graph.change_logs[0].steps.len() <= KEPT);
}

#[test]
fn links_between_shown_resources_name_the_pages_that_show_them() {
    let mut graph = Graph::new();
    let page = pages(&mut graph, 3);
    let held = graph.structural_input_key();
    let resource = |graph: &mut Graph, page| graph.ensure_surface_resource(page).unwrap();
    let (first, second) = (resource(&mut graph, page[0]), resource(&mut graph, page[1]));
    assert_eq!(
        graph.changes_since(held).unwrap().pages,
        [page[0], page[1]]
    );
    let held = graph.structural_input_key();
    graph
        .try_assert_semantic_statement_by_resource_ids(
            first,
            second,
            crate::graph::SemanticStatementSpec {
                predicate: mere::profile::core::iri(REL_CITES).into(),
                label: None,
                graph_scope: crate::types::GraphScope::Default,
                provenance_iri: None,
                asserted_at_ms: None,
                basis: Default::default(),
            },
        )
        .unwrap();
    assert_eq!(
        graph.changes_since(held).unwrap().pairs,
        [(page[0], page[1])]
    );
    let held = graph.structural_input_key();
    assert!(graph.set_shown_resource(graph.get_node(page[2]).unwrap().id, Some(first)));
    let changes = graph.changes_since(held).unwrap();
    assert_eq!(changes.pages, [page[2]]);
    assert_eq!(changes.pairs, [(page[1], page[2])]);
}

#[test]
fn installed_facets_name_only_the_pages_they_change() {
    use crate::graph::node_facets::{SEMANTIC_CLASSIFICATIONS, VISIT_HISTORY};
    let mut graph = Graph::new();
    let page = pages(&mut graph, 3);
    let mut facets = graph.facets().clone();
    for (key, facet, value) in [
        (page[0], VISIT_HISTORY, serde_json::json!({"last_visited_ms": 5})),
        (page[1], SEMANTIC_CLASSIFICATIONS, serde_json::json!([])),
        (page[2], "web.page", serde_json::json!({"version": 1})),
    ] {
        let id = graph.get_node(key).unwrap().id;
        facets
            .set(id, periplus::FacetId::new(facet), value, &periplus::AcceptAll)
            .unwrap();
    }
    let keys = |graph: &Graph| [graph.visit_input_key(), graph.description_input_key()];
    let [visits, described] = keys(&graph);
    graph.install_facets(facets.clone()).unwrap();
    assert_eq!(graph.changes_since(visits).unwrap().pages, [page[0]]);
    assert_eq!(graph.changes_since(described).unwrap().pages, [page[1]]);
    let settled = keys(&graph);
    graph.overlay_facets(facets).unwrap();
    assert_eq!(keys(&graph), settled, "the same values again");
}
