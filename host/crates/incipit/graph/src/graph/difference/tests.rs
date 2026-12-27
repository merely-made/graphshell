use hodograph::TransitionKind;
use mere::model::Attributed;
use mere::session::{OnRefusal, SessionGraph};

use super::*;
use crate::graph::revert::tests::{add, apply_all, facet, id, relate, tag, title};
use crate::persistence::PersistedResourceFacet;

fn remove(n: u128) -> CapturedDelta {
    CapturedDelta::ReplayRemoveNodeById {
        node_id: id(n).to_string(),
    }
}

fn visit(n: u128, url: &str, at: u64) -> CapturedDelta {
    CapturedDelta::ReplayNavigateNodeById {
        node_id: id(n).to_string(),
        url: url.into(),
        transition: TransitionKind::LinkClick,
        timestamp_ms: at,
        last_session_visited: 1,
    }
}

fn resource(iri: &str, facets: &[(&str, &str)]) -> CapturedDelta {
    CapturedDelta::ReplaySetResourceRecordById {
        resource_id: periplus::resource_id(iri).to_string(),
        record: Some(PersistedResourceRecord {
            canonical_iri: periplus::canonical_url(iri),
            facets: facets
                .iter()
                .map(|(facet, value)| PersistedResourceFacet {
                    facet: (*facet).into(),
                    value_json: (*value).into(),
                })
                .collect(),
        }),
    }
}

fn with(base: &Graph, edits: &[CapturedDelta]) -> Graph {
    let mut graph = base.clone();
    apply_all(&mut graph, edits);
    graph
}

fn same(a: &Graph, b: &Graph) {
    let rest = difference(a, b);
    assert_eq!(rest, Revert::default());
    let plain = |graph: &Graph| {
        let mut value = serde_json::to_value((graph.to_snapshot_at(0), graph.facets())).unwrap();
        fn sort(value: &mut Value) {
            match value {
                Value::Array(rows) => {
                    rows.iter_mut().for_each(sort);
                    rows.sort_by_key(Value::to_string);
                },
                Value::Object(fields) => {
                    for name in ["visits", "owners", "entries", "position_x", "position_y"] {
                        fields.remove(name);
                    }
                    fields.values_mut().for_each(sort);
                },
                _ => {},
            }
        }
        sort(&mut value);
        value
    };
    assert_eq!(plain(a), plain(b));
}

fn base() -> Graph {
    with(
        &Graph::new(),
        &[
            add(1),
            add(2),
            add(3),
            title(1, "One"),
            tag(1, "kept"),
            facet(1, "note.text", "\"first\""),
            relate(1, 2),
            relate(2, 3),
            resource("https://r.test/a", &[("doc.kind", "1")]),
            visit(1, "https://1.test/a", 10),
        ],
    )
}

fn merged(shared: &Graph, ours: &Graph, theirs: &Graph) -> (Graph, Vec<Ask>) {
    let there = combine(shared, ours, theirs);
    (with(ours, &there.edits), there.asks)
}

fn both_ways(shared: &Graph, ours: &Graph, theirs: &Graph) -> Graph {
    let (a, asks) = merged(shared, ours, theirs);
    assert_eq!(asks, []);
    let (b, asks) = merged(shared, theirs, ours);
    assert_eq!(asks, []);
    same(&a, &b);
    a
}

#[test]
fn a_difference_turns_one_graph_into_the_other_both_ways() {
    let held = base();
    let wanted = with(
        &held,
        &[
            remove(3),
            add(4),
            title(4, "Four"),
            title(1, "Uno"),
            tag(2, "new"),
            facet(1, "note.text", "\"second\""),
            facet(4, "note.text", "\"fourth\""),
            relate(4, 1),
            resource("https://r.test/a", &[("doc.kind", "2")]),
            resource("https://r.test/b", &[]),
            CapturedDelta::ReplaySetShownResourceById {
                surface_id: id(1).to_string(),
                resource_id: Some(periplus::resource_id("https://r.test/a").to_string()),
            },
            visit(1, "https://1.test/b", 20),
            visit(4, "https://4.test/a", 30),
        ],
    );
    for (from, to) in [(&held, &wanted), (&wanted, &held), (&Graph::new(), &wanted)] {
        let step = difference(from, to);
        assert_eq!(step.kept, []);
        same(&with(from, &step.edits), to);
    }
    assert_eq!(difference(&held, &held.clone()), Revert::default());
}

#[test]
fn work_on_different_parts_is_all_kept() {
    let shared = base();
    let ours = with(
        &shared,
        &[
            title(1, "Ours"),
            add(5),
            relate(5, 1),
            visit(1, "https://1.test/ours", 20),
        ],
    );
    let theirs = with(
        &shared,
        &[
            tag(1, "theirs"),
            title(2, "Two"),
            relate(1, 3),
            visit(1, "https://1.test/theirs", 30),
            resource("https://r.test/a", &[("doc.kind", "1"), ("doc.more", "2")]),
        ],
    );
    let now = both_ways(&shared, &ours, &theirs);
    let (_, node) = now.get_node_by_id(id(1)).unwrap();
    assert_eq!(node.title, "Ours");
    assert_eq!(
        node.primary_address().as_url_str(),
        "https://1.test/theirs",
        "the page is where it was left last"
    );
    assert!(node.tags.contains("theirs") && node.tags.contains("kept"));
    assert_eq!(now.get_node_by_id(id(2)).unwrap().1.title, "Two");
    assert_eq!(revert::edges_between(&now, id(5), id(1)).len(), 1);
    assert_eq!(revert::edges_between(&now, id(1), id(3)).len(), 1);
    assert_eq!(now.nav.trails()[&id(1).to_string()].visits.len(), 3);
}

#[test]
fn the_same_field_changed_twice_is_asked_about() {
    let shared = base();
    let ours = with(&shared, &[title(1, "Ours")]);
    let theirs = with(&shared, &[title(1, "Theirs")]);
    let (now, asks) = merged(&shared, &ours, &theirs);
    assert_eq!(now.get_node_by_id(id(1)).unwrap().1.title, "Ours");
    assert_eq!(
        asks,
        [Ask {
            part: Part::Title(id(1)),
            shared: Some("One".into()),
            ours: Some("Ours".into()),
            theirs: Some("Theirs".into()),
        }]
    );
    let alike = with(&shared, &[title(1, "Ours"), tag(1, "x")]);
    both_ways(&shared, &ours, &alike);
}

#[test]
fn a_page_removed_here_and_changed_there_stays() {
    let shared = base();
    let removed = with(&shared, &[remove(2)]);
    for change in [title(2, "Kept"), relate(2, 1)] {
        let changed = with(&shared, &[change]);
        same(&both_ways(&shared, &removed, &changed), &changed);
    }
    let elsewhere = with(&shared, &[title(3, "Three")]);
    let now = both_ways(&shared, &removed, &elsewhere);
    assert!(now.get_node_by_id(id(2)).is_none());
    assert_eq!(now.get_node_by_id(id(3)).unwrap().1.title, "Three");
}

#[test]
fn links_added_to_one_pair_on_both_sides_are_both_kept() {
    let shared = with(&Graph::new(), &[add(1), add(2)]);
    let link = |predicate: &str| CapturedDelta::ReplayAssertRelationByIds {
        from_id: id(1).to_string(),
        to_id: id(2).to_string(),
        relation: crate::graph::RelationClaim::new(predicate, None),
    };
    let ours = with(&shared, &[link("https://vocab.test/one")]);
    let theirs = with(&shared, &[link("https://vocab.test/two")]);
    let now = both_ways(&shared, &ours, &theirs);
    let edges = revert::edges_between(&now, id(1), id(2));
    let count: usize = edges
        .iter()
        .map(|edge| edge.retained_assertions().len())
        .sum();
    assert_eq!(count, 2);

    let dropped = with(
        &now,
        &[CapturedDelta::ReplaySetEdgesByIds {
            from_id: id(1).to_string(),
            to_id: id(2).to_string(),
            edges: revert::edges_between(&ours, id(1), id(2)),
        }],
    );
    let more = with(&now, &[link("https://vocab.test/three")]);
    let now = both_ways(&now, &dropped, &more);
    let predicates: BTreeSet<_> = revert::edges_between(&now, id(1), id(2))
        .iter()
        .flat_map(|edge| edge.retained_assertions().to_vec())
        .map(|statement| statement.predicate)
        .collect();
    assert_eq!(predicates.len(), 2);
    assert!(!predicates.contains("https://vocab.test/two"));
}

#[test]
fn tags_added_on_both_sides_are_both_kept() {
    let shared = base();
    let ours = with(&shared, &[tag(1, "b")]);
    let theirs = with(&shared, &[tag(1, "a")]);
    let now = both_ways(&shared, &ours, &theirs);
    assert_eq!(now.get_node_by_id(id(1)).unwrap().1.tags.len(), 3);
}

#[test]
fn a_page_made_on_both_sides_joins_part_by_part() {
    let shared = Graph::new();
    let ours = with(&shared, &[add(1), tag(1, "a"), facet(1, "x.a", "1")]);
    let theirs = with(&shared, &[add(1), tag(1, "b"), facet(1, "x.b", "2")]);
    let now = both_ways(&shared, &ours, &theirs);
    let state = revert::node_state(&now, id(1)).unwrap();
    assert_eq!(state.tags.len(), 2);
    assert!(state.facets.contains_key("x.a") && state.facets.contains_key("x.b"));
}

#[test]
#[ignore = "prints timings for a large session"]
fn a_large_session_is_compared_and_combined() {
    let mut edits: Vec<_> = (1..=10_000).map(add).collect();
    edits.extend((2..=10_000).map(|n| relate(n, n / 2)));
    edits.push(CapturedDelta::ReplaySetNodeTrails {
        trails: (1..=10_000)
            .map(|n| NodeTrail {
                node_id: id(n).to_string(),
                visits: (0..10)
                    .map(|at| crate::graph::TrailVisit {
                        url: format!("https://{n}.test/{at}"),
                        at_ms: at + 1,
                        transition: Some(TransitionKind::LinkClick),
                        parent: (at as u32).checked_sub(1),
                        forward: (at < 9).then_some(at as u32 + 1),
                        seen_ms: at + 1,
                    })
                    .collect(),
                origin: Some(0),
                current: Some(9),
                ..Default::default()
            })
            .collect(),
    });
    let shared = with(&Graph::new(), &edits);
    let ours = with(
        &shared,
        &[title(5, "ours"), visit(5, "https://5.test/x", 99)],
    );
    let theirs = with(
        &shared,
        &[title(6, "theirs"), visit(6, "https://6.test/x", 99)],
    );
    let clock = std::time::Instant::now();
    let whole = difference(&Graph::new(), &shared);
    println!(
        "everything: {} edits, {:?}",
        whole.edits.len(),
        clock.elapsed()
    );
    let clock = std::time::Instant::now();
    let small = difference(&shared, &ours);
    println!(
        "two changes: {} edits, {:?}",
        small.edits.len(),
        clock.elapsed()
    );
    let clock = std::time::Instant::now();
    let both = combine(&shared, &ours, &theirs);
    println!(
        "combining: {} edits, {:?}",
        both.edits.len(),
        clock.elapsed()
    );
    assert_eq!(both.asks, []);
}

#[test]
#[ignore = "prints what one saved change costs"]
fn what_one_saved_change_costs() {
    for pages in [1_000, 10_000] {
        let mut edits: Vec<_> = (1..=pages).map(add).collect();
        edits.extend((2..=pages).map(|n| relate(n, n / 2)));
        let held = with(&Graph::new(), &edits);
        let clock = std::time::Instant::now();
        let mut next = held.clone();
        let copied = clock.elapsed();
        let clock = std::time::Instant::now();
        let mut carry = Graph::carry_from(&next);
        let carried = clock.elapsed();
        let clock = std::time::Instant::now();
        next.replay_carried(
            &mut carry,
            &[Attributed {
                author: crate::graph::Author::user(),
                delta: title(5, "changed"),
            }],
            OnRefusal::Stop,
        )
        .unwrap();
        let replayed = clock.elapsed();
        let clock = std::time::Instant::now();
        let bytes = serde_json::to_vec(&(next.to_snapshot_at(0), next.facets())).unwrap();
        println!(
            "one change, edits, {pages} pages: copy {copied:?}, carry {carried:?}, replay {replayed:?}, write {} bytes in {:?}",
            bytes.len(),
            clock.elapsed()
        );
    }
}
