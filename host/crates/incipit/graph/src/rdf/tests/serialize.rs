use super::*;
use crate::graph::SemanticStatementSpec;
use crate::graph::apply::assert_semantic_relation_in_scope;
use crate::rdf::apply_import;
use crate::types::{GraphScope, NodeProperty};
#[allow(unused_imports)]
use mere::formats::serialize::*;
#[allow(unused_imports)]
use mere::*;

fn rich_graph() -> Graph {
    let mut graph = Graph::new();
    let a = graph.add_node("https://a.test".to_string(), Default::default());
    let b = graph.add_node("https://b.test".to_string(), Default::default());
    let c = graph.add_node("https://c.test".to_string(), Default::default());

    graph.get_node_mut(a).expect("a").title = "Article A".to_string();
    assert!(graph.insert_node_tags(a, vec!["research".into()]));

    assert_semantic_relation_in_scope(
        &mut graph,
        a,
        b,
        mere::profile::core::iri(mere::profile::core::ids::REL_CITES),
        Some("cited in the intro".to_string()),
        GraphScope::Source,
    );
    let edge = graph
        .projected_relations_between(a, b)
        .next()
        .expect("edge")
        .0;
    let statement = graph
        .get_relation_mut(edge)
        .and_then(|p| p.assertions.statements.iter_mut().next())
        .expect("statement");
    statement.provenance_iri = Some("https://persona.test/mark".to_string());
    statement.asserted_at_ms = Some(1_720_000_000_000);

    graph.assert_semantic_statement(
        a,
        c,
        SemanticStatementSpec {
            predicate: "https://example.test/vocab#inspiredBy".to_string(),
            ..Default::default()
        },
    );

    let mut published = NodeProperty::new(
        "https://schema.org/datePublished".to_string(),
        "2026-07-04".to_string(),
    )
    .with_graph_scope(GraphScope::User);
    published.datatype = Some("http://www.w3.org/2001/XMLSchema#date".to_string());
    crate::graph::apply::apply_graph_delta(
        &mut graph,
        crate::graph::apply::GraphDelta::AppendNodeProperty {
            key: a,
            property: published,
        },
    );

    graph
}

fn sorted_dataset(graph: &Graph) -> Vec<String> {
    let mut lines: Vec<String> = mere::dataset_quads(graph)
        .iter()
        .map(|quad| format!("{quad} ."))
        .collect();
    lines.sort();
    lines
}

#[test]
fn nquads_round_trip_is_lossless_and_drops_vocabulary() {
    let graph = rich_graph();
    let text = to_nquads(&graph);

    assert!(
        text.contains("http://purl.org/spar/cito/cites"),
        "N-Quads file publishes the vocabulary alignment"
    );

    let contribution = from_nquads_envelope(&text, "gate").expect("parse N-Quads");
    let mut reimported = Graph::new();
    let outcome = apply_import(&mut reimported, &contribution);
    assert_eq!(outcome.edges_skipped, 0, "self-contained contribution");

    assert_eq!(
        sorted_dataset(&graph),
        sorted_dataset(&reimported),
        "graph -> N-Quads -> contribution -> graph is lossless under the profile"
    );
}

#[test]
fn trig_round_trip_matches_nquads() {
    let graph = rich_graph();
    let text = to_trig(&graph).expect("serialize TriG");

    let contribution = from_trig_envelope(&text, "gate").expect("parse TriG");
    let mut reimported = Graph::new();
    apply_import(&mut reimported, &contribution);

    assert_eq!(
        sorted_dataset(&graph),
        sorted_dataset(&reimported),
        "TriG carries the same dataset as N-Quads"
    );
}
