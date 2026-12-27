use crate::graph::{Graph, SemanticStatementSpec};
use mere::query::{IndexedDataset, View, plain_text, sparql, sparql_on};
use oxrdf::{GraphName, Literal, NamedNode, Quad};

fn named(iri: &str) -> NamedNode {
    NamedNode::new(iri).unwrap()
}

fn rows(dataset: &IndexedDataset, query: &str, view: View) -> Vec<Vec<Option<String>>> {
    let mut rows = sparql_on(dataset, query, view, Default::default())
        .unwrap()
        .table(plain_text)
        .1;
    rows.sort();
    rows
}

#[test]
fn terms_the_dataset_lacks_match_nothing_and_round_trip() {
    let dataset = IndexedDataset::from_quads([(
        Quad::new(
            named("https://a.test/s"),
            named("https://a.test/p"),
            Literal::new_simple_literal("x"),
            GraphName::DefaultGraph,
        ),
        true,
    )]);
    assert!(
        rows(
            &dataset,
            "SELECT ?o WHERE { <https://missing.test/> ?p ?o }",
            View::Live
        )
        .is_empty()
    );
    assert_eq!(
        rows(
            &dataset,
            "SELECT ?v (COUNT(*) AS ?n) WHERE { VALUES ?k { 1 2 3 } BIND(CONCAT(\"new-\", \"term\") AS ?v) } GROUP BY ?v",
            View::Live,
        ),
        vec![vec![Some("new-term".into()), Some("3".into())]]
    );
    assert_eq!(
        rows(
            &dataset,
            "SELECT ?x WHERE { VALUES ?x { <https://missing.test/> } }",
            View::Live
        ),
        vec![vec![Some("https://missing.test/".into())]]
    );
}

#[test]
fn withdrawn_rows_are_read_by_the_history_view_only() {
    let graph_name = named("https://a.test/g");
    let quad = |object: &str| {
        Quad::new(
            named("https://a.test/s"),
            named("https://a.test/p"),
            named(object),
            graph_name.clone(),
        )
    };
    let dataset = IndexedDataset::from_quads([
        (quad("https://a.test/held"), true),
        (quad("https://a.test/gone"), false),
        (quad("https://a.test/held"), false),
    ]);
    let query = "SELECT ?o WHERE { GRAPH ?g { ?s ?p ?o } }";
    assert_eq!(
        rows(&dataset, query, View::Live),
        vec![vec![Some("https://a.test/held".into())]]
    );
    assert_eq!(rows(&dataset, query, View::History).len(), 2);
    assert!(!dataset.is_empty());
    assert!(dataset.memory_bytes() > 0);
}

#[test]
fn for_graph_is_current_until_the_kernel_counters_move() {
    let mut graph = Graph::new();
    let a = graph.add_node("https://a.test/a".into(), Default::default());
    let b = graph.add_node("https://a.test/b".into(), Default::default());
    let dataset = IndexedDataset::for_graph(&graph);
    assert!(dataset.is_current(&graph));
    graph.assert_semantic_statement(
        a,
        b,
        SemanticStatementSpec {
            predicate: "https://a.test/next".into(),
            ..Default::default()
        },
    );
    assert!(!dataset.is_current(&graph), "a mutation moves the key");
    let query = "SELECT ?o WHERE { <https://a.test/a> <https://a.test/next> ?o }";
    assert!(
        rows(&dataset, query, View::Live).is_empty(),
        "the held dataset is the old revision"
    );
    let now = sparql(&graph, query).unwrap();
    assert_eq!(now.table(plain_text).1.len(), 1);
    assert!(!IndexedDataset::from_quads([]).is_current(&graph));
}

#[test]
fn a_dataset_is_current_for_its_own_graph_not_an_equal_one() {
    let build = || {
        let mut graph = Graph::new();
        graph.add_node("https://a.test/a".into(), Default::default());
        graph
    };
    let mut a = build();
    let b = build();
    assert_eq!(a.revision(), b.revision());
    assert_eq!(a.content_revision(), b.content_revision());
    let dataset = IndexedDataset::for_graph(&a);
    assert!(dataset.is_current(&a));
    assert!(!dataset.is_current(&b), "same counters, different graph");
    a.add_node("https://a.test/b".into(), Default::default());
    assert!(!dataset.is_current(&a));
}
