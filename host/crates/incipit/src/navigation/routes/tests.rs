use super::*;
use crate::navigation::relationships;
use kernel::graph::NavigationTrigger;
use kernel::graph::RelationClaim;
use kernel::graph::apply::{GraphDelta, add_node, apply_graph_delta, assert_relation};
use kernel::graph::fixtures::GraphFixtures;
use kernel::workspace::ids as ws;
use mere::profile::core::ids;
use mere::profile::intern::TermId;

struct Pages {
    graph: Graph,
    keys: Vec<NodeKey>,
}

fn id(page: usize) -> Uuid {
    Uuid::from_u128(page as u128 + 1)
}

impl Pages {
    fn new(titles: &[&str]) -> Self {
        let mut graph = Graph::new();
        let keys = titles
            .iter()
            .enumerate()
            .map(|(page, title)| {
                let key = add_node(
                    &mut graph,
                    Some(id(page)),
                    format!("https://pages.test/{page}"),
                    Default::default(),
                );
                graph.get_node_mut(key).unwrap().title = (*title).into();
                key
            })
            .collect();
        Self { graph, keys }
    }

    fn link(&mut self, from: usize, to: usize, kind: TermId) {
        let (from, to) = (self.keys[from], self.keys[to]);
        assert_relation(&mut self.graph, from, to, RelationClaim::of(kind)).unwrap();
    }

    fn visit(&mut self, from: usize, to: usize) {
        apply_graph_delta(
            &mut self.graph,
            GraphDelta::AppendTraversal {
                from: self.keys[from],
                to: self.keys[to],
                trigger: NavigationTrigger::Unknown,
                timestamp_ms: Some(1),
            },
        );
    }

    fn query(from: usize, to: usize) -> RouteQuery<u8> {
        RouteQuery::new(7, id(from), id(to))
    }

    fn ask(&self, query: RouteQuery<u8>) -> Routes<u8> {
        let answer = find_routes(&self.graph, &query);
        assert!(answer.is_current(&self.graph));
        for step in answer.routes.iter().flat_map(|route| &route.steps) {
            assert!(!step.relations.is_empty());
            for index in 0..step.relations.len() {
                let there = step.target(7, index).unwrap();
                assert!(
                    relationships(7, &self.graph, step.from)
                        .iter()
                        .any(|row| row.target == there
                            && row.relationship == step.relations[index].label)
                );
                let mut back = there;
                std::mem::swap(&mut back.source, &mut back.member);
                back.incoming = !back.incoming;
                assert!(
                    relationships(7, &self.graph, step.to)
                        .iter()
                        .any(|row| row.target == back)
                );
            }
        }
        answer
    }

    fn sentences(&self, answer: &Routes<u8>) -> Vec<String> {
        answer
            .routes
            .iter()
            .map(|route| route_text(&route_sentence(&self.graph, route)))
            .collect()
    }
}

fn through(answer: &Routes<u8>) -> Vec<Vec<usize>> {
    answer
        .routes
        .iter()
        .map(|route| {
            route
                .members()
                .map(|member| member.as_u128() as usize - 1)
                .collect()
        })
        .collect()
}

#[test]
fn a_direct_link_reads_from_either_end() {
    let mut pages = Pages::new(&["Field notes", "Drift survey"]);
    pages.link(0, 1, ids::REL_CITES);
    let there = pages.ask(Pages::query(0, 1));
    assert_eq!(there.end, RouteEnd::Complete);
    assert_eq!(pages.sentences(&there), ["Field notes cites Drift survey."]);
    assert_eq!(route_names(&pages.graph, &there.routes), ["Directly"]);
    let back = pages.ask(Pages::query(1, 0));
    assert_eq!(
        pages.sentences(&back),
        ["Drift survey is cited by Field notes."]
    );
}

#[test]
fn a_chain_reads_with_and_against_its_links() {
    let mut pages = Pages::new(&["Field notes", "Drift survey", "Tide tables"]);
    pages.link(0, 1, ids::REL_CITES);
    pages.link(2, 1, ids::REL_HYPERLINK);
    let answer = pages.ask(Pages::query(0, 2));
    assert_eq!(
        pages.sentences(&answer),
        ["Field notes cites Drift survey, which is linked from Tide tables."]
    );
    assert!(answer.routes[0].steps[1].relations[0].against);
    assert_eq!(
        route_names(&pages.graph, &answer.routes),
        ["By way of Drift survey"]
    );
}

#[test]
fn several_relations_between_two_pages_are_one_step() {
    let mut pages = Pages::new(&["A page", "B page"]);
    pages.link(0, 1, ids::REL_HYPERLINK);
    pages.link(1, 0, ids::REL_QUOTES);
    pages.link(0, 1, ids::REL_CITES);
    pages.visit(0, 1);
    let answer = pages.ask(Pages::query(0, 1));
    assert_eq!(answer.routes.len(), 1);
    let labels: Vec<_> = answer.routes[0].steps[0]
        .relations
        .iter()
        .map(|relation| relation.label.as_str())
        .collect();
    assert_eq!(labels, ["Cites", "Quoted by", "Links to", "Went to"]);
    assert_eq!(
        pages.sentences(&answer),
        ["A page cites B page (and 3 more)."]
    );
}

#[test]
fn alternatives_keep_one_order() {
    let mut pages = Pages::new(&["Start", "Zinc", "Alum", "Moss", "Reed", "End"]);
    for (middle, kind) in [
        (1, ids::REL_CITES),
        (2, ids::REL_HYPERLINK),
        (3, ids::REL_CITES),
    ] {
        pages.link(0, middle, kind);
        pages.link(middle, 5, kind);
    }
    pages.link(1, 4, ids::REL_CITES);
    pages.link(4, 5, ids::REL_CITES);
    let mut query = Pages::query(0, 5);
    let answer = pages.ask(query);
    assert_eq!(through(&answer), [[0, 3, 5], [0, 1, 5], [0, 2, 5]]);
    for _ in 0..8 {
        assert_eq!(pages.ask(query), answer);
    }
    query.limits.routes = 20;
    let every = pages.ask(query);
    assert_eq!(every.end, RouteEnd::Complete);
    assert_eq!(through(&every)[..3], through(&answer)[..]);
    assert_eq!(through(&every)[3], [0, 1, 4, 5]);
    assert_eq!(every.routes.len(), 4);
    assert_eq!(
        route_names(&pages.graph, &every.routes),
        [
            "By way of Moss",
            "By way of Zinc",
            "By way of Alum",
            "By way of Reed"
        ]
    );
}

#[test]
fn every_simple_route_is_found_once_and_in_order() {
    let titles: Vec<String> = (0..7).map(|page| format!("Page {page}")).collect();
    let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
    let mut pages = Pages::new(&titles);
    let mut joined = [[false; 7]; 7];
    let mut roll = 11u32;
    for a in 0..7 {
        for b in 0..7 {
            roll = roll.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            if a < b && (roll >> 16) % 5 < 3 {
                let kind = if roll >> 20 & 1 == 0 {
                    ids::REL_CITES
                } else {
                    ids::REL_HYPERLINK
                };
                pages.link(a, b, kind);
                joined[a][b] = true;
                joined[b][a] = true;
            }
        }
    }
    fn walk(at: usize, path: &mut Vec<usize>, joined: &[[bool; 7]; 7], out: &mut Vec<Vec<usize>>) {
        if at == 6 {
            out.push(path.clone());
            return;
        }
        for next in 0..7 {
            if joined[at][next] && !path.contains(&next) {
                path.push(next);
                walk(next, path, joined, out);
                path.pop();
            }
        }
    }
    let mut expected = Vec::new();
    walk(0, &mut vec![0], &joined, &mut expected);
    let mut query = Pages::query(0, 6);
    query.limits.routes = 10_000;
    query.limits.visited = 10_000_000;
    let found = through(&pages.ask(query));
    assert!(expected.len() > 10);
    assert!(found.windows(2).all(|pair| pair[0].len() <= pair[1].len()));
    let (mut a, mut b) = (found, expected);
    a.sort();
    b.sort();
    assert_eq!(a, b);
}

#[test]
fn a_cycle_is_walked_once_each_way() {
    let mut pages = Pages::new(&["A", "B", "C", "D"]);
    for page in 0..4 {
        pages.link(page, (page + 1) % 4, ids::REL_CITES);
    }
    pages.link(0, 0, ids::REL_CITES);
    let answer = pages.ask(Pages::query(0, 2));
    assert_eq!(through(&answer), [[0, 1, 2], [0, 3, 2]]);
}

#[test]
fn ends_say_why_there_is_no_route() {
    let mut pages = Pages::new(&["A", "B", "C"]);
    pages.link(0, 1, ids::REL_CITES);
    let mut query = Pages::query(0, 2);
    assert_eq!(pages.ask(query).end, RouteEnd::NotConnected);
    query.to = id(0);
    assert_eq!(pages.ask(query).end, RouteEnd::SamePage);
    query.to = Uuid::from_u128(99);
    assert_eq!(pages.ask(query).end, RouteEnd::MissingPage(query.to));
    query.from = Uuid::nil();
    assert_eq!(pages.ask(query).end, RouteEnd::MissingPage(Uuid::nil()));
}

#[test]
fn each_limit_stops_the_search() {
    let mut pages = Pages::new(&["A", "B", "C", "D", "E"]);
    for page in 0..4 {
        pages.link(page, page + 1, ids::REL_CITES);
    }
    let mut query = Pages::query(0, 4);
    query.limits.hops = 3;
    let far = pages.ask(query);
    assert_eq!((far.routes.len(), far.end), (0, RouteEnd::SearchLimit));
    query.limits.hops = 4;
    assert_eq!(pages.ask(query).end, RouteEnd::Complete);
    query.limits.visited = 2;
    let tired = pages.ask(query);
    assert_eq!((tired.routes.len(), tired.end), (0, RouteEnd::SearchLimit));

    pages.link(0, 4, ids::REL_CITES);
    query.limits.visited = 3;
    let part = pages.ask(query);
    assert_eq!(
        (through(&part), part.end),
        (vec![vec![0, 4]], RouteEnd::SearchLimit)
    );

    query.limits = RouteLimits {
        routes: 1,
        ..Default::default()
    };
    let one = pages.ask(query);
    assert_eq!((one.routes.len(), one.end), (1, RouteEnd::Complete));
}

#[test]
fn a_route_through_a_visit_comes_after_a_longer_one_without() {
    let mut pages = Pages::new(&["Start", "Left", "Right", "End"]);
    pages.visit(0, 3);
    pages.link(0, 1, ids::REL_CITES);
    pages.link(1, 2, ids::REL_HYPERLINK);
    pages.link(2, 3, ids::REL_CITES);
    let mut query = Pages::query(0, 3);
    let answer = pages.ask(query);
    assert_eq!(through(&answer), [vec![0, 1, 2, 3], vec![0, 3]]);
    assert_eq!(pages.sentences(&answer)[1], "You left Start for End.");
    assert!(answer.routes[1].needs_visit() && !answer.routes[0].needs_visit());
    let back = pages.ask(Pages::query(3, 0));
    assert_eq!(pages.sentences(&back)[1], "You reached End from Start.");

    query.visits = false;
    assert_eq!(through(&pages.ask(query)), [[0, 1, 2, 3]]);

    let mut only = Pages::new(&["Start", "Middle", "End"]);
    only.link(0, 1, ids::REL_CITES);
    only.visit(1, 2);
    let mut query = Pages::query(0, 2);
    assert_eq!(
        only.sentences(&only.ask(query)),
        ["Start cites Middle, which you left for End."]
    );
    query.visits = false;
    assert_eq!(only.ask(query).end, RouteEnd::NotConnected);
}

#[test]
fn a_withdrawn_link_leaves_every_answer() {
    let mut pages = Pages::new(&["A", "B"]);
    pages.link(0, 1, ids::REL_CITES);
    pages.link(0, 1, ids::REL_QUOTES);
    let before = pages.ask(Pages::query(0, 1));
    assert_eq!(before.routes[0].steps[0].relations.len(), 2);
    for (kind, left) in [(ids::REL_CITES, 1), (ids::REL_QUOTES, 0)] {
        apply_graph_delta(
            &mut pages.graph,
            GraphDelta::RetractRelations {
                from: pages.keys[0],
                to: pages.keys[1],
                selector: RelationTerm::of(kind).selector(),
            },
        );
        assert!(!before.is_current(&pages.graph));
        let after = pages.ask(Pages::query(0, 1));
        let held: usize = after
            .routes
            .iter()
            .map(|r| r.steps[0].relations.len())
            .sum();
        assert_eq!(held, left);
    }
    assert_eq!(pages.ask(Pages::query(0, 1)).end, RouteEnd::NotConnected);
}

#[test]
fn every_relation_reads_as_a_verb() {
    let verbs = words::every_verb();
    assert!(verbs.len() > 40);
    for verb in verbs.iter().flat_map(|(there, back)| [there, back]) {
        let first = verb.split(' ').next().unwrap();
        assert!(first.ends_with('s'), "{verb}");
        assert_eq!(verb, &verb.to_lowercase());
    }
    let tiles = RelationTerm::of(ws::REL_ARRANGEMENT_TILE_GROUP);
    assert!(search::standing(&tiles) > search::standing(&RelationTerm::of(ids::REL_HYPERLINK)));
}
