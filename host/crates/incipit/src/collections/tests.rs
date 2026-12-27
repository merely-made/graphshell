use super::*;
use kernel::graph::RelationTerm;
use kernel::graph::fixtures::GraphFixtures;

fn pages(graph: &mut Graph, count: usize) -> Vec<NodeKey> {
    (0..count)
        .map(|at| {
            let url = format!("https://{at}.example/");
            apply::add_node(
                graph,
                Some(Uuid::from_u128(at as u128 + 1)),
                url,
                Default::default(),
            )
        })
        .collect()
}

fn named(graph: &mut Graph, at: u128, name: &str) -> NodeKey {
    create(graph, Uuid::from_u128(1_000 + at), name).unwrap()
}

fn listed(graph: &Graph) -> Vec<Collection> {
    let mut index = CollectionIndex::default();
    index.refresh(graph);
    index.listed().to_vec()
}

#[test]
fn a_collection_holds_a_page_once_and_lets_it_go() {
    let mut graph = Graph::new();
    let page = pages(&mut graph, 3);
    let reading = named(&mut graph, 0, "  To   read ");
    assert_eq!(graph.node_display_label(reading), "To read");
    assert!(is_collection(&graph, reading) && !is_collection(&graph, page[0]));

    assert!(add(&mut graph, reading, page[0]));
    assert!(add(&mut graph, reading, page[1]));
    assert!(!add(&mut graph, reading, page[0]), "a page is in it once");
    assert_eq!(members(&graph, reading), [page[0], page[1]]);
    assert_eq!(holders(&graph, page[1]), [reading]);
    assert!(holders(&graph, page[2]).is_empty());

    assert_eq!(remove(&mut graph, reading, page[0], |_| true).withdrawn, 1);
    assert_eq!(members(&graph, reading), [page[1]]);
    assert_eq!(
        remove(&mut graph, reading, page[0], |_| true),
        Retraction::default()
    );
    assert!(add(&mut graph, reading, page[0]), "and can come back");
    assert_eq!(graph.node_count(), 4, "pages stay in the graph either way");
}

#[test]
fn a_membership_the_rule_keeps_stays() {
    let mut graph = Graph::new();
    let page = pages(&mut graph, 1)[0];
    let reading = named(&mut graph, 0, "To read");
    add(&mut graph, reading, page);
    let kept = remove(&mut graph, reading, page, |_| false);
    assert_eq!((kept.withdrawn, kept.refused), (0, 1));
    assert_eq!(members(&graph, reading), [page]);
}

#[test]
fn any_page_that_contains_others_is_a_collection() {
    let mut graph = Graph::new();
    let page = pages(&mut graph, 2);
    let predicate = "https://mere.computer/ns/rel#containment.collection-member";
    assert_eq!(RelationTerm::predicate(predicate), RelationTerm::of(MEMBER));
    let claim = RelationClaim::new(predicate, None);
    apply::assert_relation(&mut graph, page[0], page[1], claim).unwrap();
    assert!(
        is_collection(&graph, page[0]),
        "without the class, as a pack would make it"
    );
    assert_eq!(listed(&graph).len(), 1);
    assert_eq!(listed(&graph)[0].url, "https://0.example/");
}

#[test]
fn a_collection_never_comes_to_lie_in_itself() {
    let mut graph = Graph::new();
    let [outer, middle, inner] =
        [(0, "Outer"), (1, "Middle"), (2, "Inner")].map(|(at, name)| named(&mut graph, at, name));
    assert!(!add(&mut graph, outer, outer));
    assert!(add(&mut graph, outer, middle));
    assert!(add(&mut graph, middle, inner));
    assert!(!add(&mut graph, inner, outer));
    assert!(!add(&mut graph, middle, outer));
    assert!(add(&mut graph, outer, inner), "twice below is fine");
}

#[test]
fn names_are_one_tidy_line() {
    let mut graph = Graph::new();
    assert_eq!(clean_name(" a\tlong\n name "), Some("a long name".into()));
    assert_eq!(clean_name(" \n"), None);
    assert!(create(&mut graph, Uuid::from_u128(7), " ").is_none());
    let reading = named(&mut graph, 0, "To read");
    assert!(create(&mut graph, Uuid::from_u128(1_000), "Again").is_none());
    assert!(!rename(&mut graph, reading, "  ") && !rename(&mut graph, reading, "To  read"));
    assert!(rename(&mut graph, reading, "Read"));
    assert_eq!(listed(&graph)[0].name, "Read");
}

#[test]
fn a_kept_index_follows_every_edit() {
    let mut graph = Graph::new();
    let page = pages(&mut graph, 6);
    let class = |graph: &mut Graph, key, value: Option<&str>| {
        let facet = CLASS_FACET.to_owned();
        let delta = match value {
            Some(value) => GraphDelta::SetNodeFacet {
                key,
                facet,
                value: value.into(),
            },
            None => GraphDelta::RemoveNodeFacet { key, facet },
        };
        apply_graph_delta(graph, delta);
    };
    let mut index = CollectionIndex::default();
    assert!(!index.refresh(&graph));
    let mut check = |graph: &Graph, expected: &[(&str, usize)]| {
        index.refresh(graph);
        assert_eq!(index.listed(), listed(graph));
        let names: Vec<_> = index
            .listed()
            .iter()
            .map(|c| (c.name.as_str(), c.members))
            .collect();
        assert_eq!(names, expected);
        assert!(!index.refresh(graph), "nothing moved since");
    };
    let zoo = named(&mut graph, 0, "zoo");
    let art = named(&mut graph, 1, "Art");
    check(&graph, &[("Art", 0), ("zoo", 0)]);
    for at in 0..4 {
        add(&mut graph, zoo, page[at]);
    }
    add(&mut graph, art, page[0]);
    check(&graph, &[("Art", 1), ("zoo", 4)]);
    assert!(graph.remove_node(page[0]));
    check(&graph, &[("Art", 0), ("zoo", 3)]);
    rename(&mut graph, zoo, "Animals");
    check(&graph, &[("Animals", 3), ("Art", 0)]);
    class(&mut graph, art, None);
    check(&graph, &[("Animals", 3)]);
    class(&mut graph, zoo, None);
    check(&graph, &[("Animals", 3)]);
    class(&mut graph, page[5], Some(COLLECTION_CLASS));
    check(&graph, &[("5.example/", 0), ("Animals", 3)]);
    class(&mut graph, page[5], Some("turnstone.web-page"));
    remove(&mut graph, zoo, page[1], |_| true);
    check(&graph, &[("Animals", 2)]);
    assert!(graph.remove_node(zoo));
    check(&graph, &[]);
    let again = named(&mut graph, 2, "In the slot of a removed page");
    add(&mut graph, again, page[2]);
    check(&graph, &[("In the slot of a removed page", 1)]);

    let mut other = Graph::new();
    named(&mut other, 9, "Another map");
    check(&other, &[("Another map", 0)]);
}
