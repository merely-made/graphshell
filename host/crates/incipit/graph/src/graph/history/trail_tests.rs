use hodograph::TransitionKind as Kind;

use super::*;

fn n(x: u128) -> Uuid {
    Uuid::from_u128(x)
}

fn trail(memory: &SharedNavigationMemory, node: Uuid) -> NodeTrail {
    memory.trails().remove(&node.to_string()).unwrap()
}

fn walked() -> SharedNavigationMemory {
    let mut memory = SharedNavigationMemory::empty();
    memory.record_visit(n(1), "a", Kind::UrlTyped, 10);
    memory.record_visit(n(1), "b", Kind::LinkClick, 20);
    memory.back(n(1), 30);
    memory.record_visit(n(1), "c", Kind::LinkClick, 40);
    memory.spawn(n(2), n(1));
    memory.record_visit(n(2), "d", Kind::TabSpawn, 50);
    memory.spawn(n(3), n(1));
    memory
}

#[test]
fn trails_carry_a_history_whole_into_an_empty_memory() {
    let memory = walked();
    let trails: Vec<_> = memory.trails().into_values().collect();
    let mut other = SharedNavigationMemory::empty();
    assert_eq!(other.set_trails(&trails), Ok(true));
    assert_eq!(other.trails(), memory.trails());
    for node in [n(1), n(2), n(3)] {
        assert_eq!(
            other.branch_projection(node),
            memory.branch_projection(node)
        );
        assert_eq!(other.semantic_summary(node), memory.semantic_summary(node));
    }
    assert_eq!(other.entry_count(), memory.entry_count());
    other.check_indices().unwrap();
    assert_eq!(
        other.set_trails(&trails),
        Ok(false),
        "again changes nothing"
    );

    let mut memory = memory;
    for memory in [&mut memory, &mut other] {
        memory.record_visit(n(3), "e", Kind::TabSpawn, 60);
        memory.back(n(1), 70);
    }
    assert_eq!(other.trails(), memory.trails(), "both walk on the same way");
}

#[test]
fn a_projection_matches_the_hydrated_history() {
    let memory = walked();
    let hydrated = memory.hydrate();
    for node in [n(1), n(2), n(3), n(9)] {
        let seen = memory.projection(node);
        let owner = hydrated.owner_id_by_identity(&NodeHistoryOwner::of(node));
        let entries: Vec<String> = owner
            .map(|owner| hydrated.linear_history_entries_of_owner(owner).unwrap())
            .unwrap_or_default()
            .into_iter()
            .map(|entry| hydrated.entry(entry).unwrap().payload.clone())
            .collect();
        let index = owner
            .and_then(|owner| hydrated.current_index_of_owner(owner).unwrap())
            .unwrap_or(0);
        assert_eq!((seen.entries, seen.current_index), (entries, index));
    }
}

#[test]
fn visits_from_both_sides_are_kept_and_the_later_place_wins() {
    let mut shared = SharedNavigationMemory::empty();
    shared.record_visit(n(1), "a", Kind::UrlTyped, 10);
    let (mut ours, mut theirs) = (shared.clone(), shared.clone());
    ours.record_visit(n(1), "ours", Kind::LinkClick, 20);
    theirs.record_visit(n(1), "theirs", Kind::LinkClick, 30);
    let (shared, ours, theirs) = (
        trail(&shared, n(1)),
        trail(&ours, n(1)),
        trail(&theirs, n(1)),
    );
    let merged = merge_trails(&shared, &ours, &theirs);
    assert_eq!(merged, merge_trails(&shared, &theirs, &ours));
    merged.check().unwrap();
    let mut memory = SharedNavigationMemory::empty();
    memory.set_trails(&[merged]).unwrap();
    let seen = memory.branch_projection(n(1));
    assert_eq!(memory.projection(n(1)).entries, ["a", "theirs"]);
    assert_eq!(seen.visits[0].alternate_children[0].url, "ours");
}

#[test]
fn a_visit_cleared_on_one_side_stays_cleared() {
    let mut shared = SharedNavigationMemory::empty();
    for (at, url) in ["a", "b", "c"].into_iter().enumerate() {
        shared.record_visit(n(1), url, Kind::LinkClick, at as u64 + 1);
    }
    let shared = trail(&shared, n(1));
    let mut ours = SharedNavigationMemory::empty();
    ours.record_visit(n(1), "a", Kind::LinkClick, 1);
    let mut cleared = trail(&ours, n(1));
    cleared.visits[0].transition = shared.visits[0].transition;
    let mut theirs = SharedNavigationMemory::empty();
    theirs.set_trails(std::slice::from_ref(&shared)).unwrap();
    theirs.record_visit(n(1), "d", Kind::LinkClick, 9);
    let merged = merge_trails(&shared, &cleared, &trail(&theirs, n(1)));
    let urls: Vec<_> = merged
        .visits
        .iter()
        .map(|visit| visit.url.as_str())
        .collect();
    assert_eq!(urls, ["a", "d"]);
    merged.check().unwrap();
}

#[test]
fn pages_started_apart_join_into_one_history() {
    let make = |url: &str, at| {
        let mut memory = SharedNavigationMemory::empty();
        memory.record_visit(n(1), url, Kind::UrlTyped, at);
        memory.record_visit(n(1), "next", Kind::LinkClick, at + 5);
        trail(&memory, n(1))
    };
    let blank = NodeTrail {
        node_id: n(1).to_string(),
        ..Default::default()
    };
    let (ours, theirs) = (make("x", 10), make("y", 12));
    let merged = merge_trails(&blank, &ours, &theirs);
    assert_eq!(merged, merge_trails(&blank, &theirs, &ours));
    merged.check().unwrap();
    assert_eq!(merged.visits.len(), 4);
}

#[test]
fn a_trail_that_loops_is_refused() {
    let mut memory = walked();
    let before = memory.clone();
    let mut looped = trail(&memory, n(1));
    looped.visits[0].parent = Some(1);
    assert!(memory.set_trails(&[looped]).is_err());
    let mut away = trail(&memory, n(1));
    away.current = Some(99);
    assert!(memory.set_trails(&[away]).is_err());
    assert_eq!(memory, before);
}

#[test]
fn graph_navigation_reads_a_trail_with_opened_from() {
    use euclid::default::Point2D;

    let mut graph = crate::graph::Graph::new();
    let parent_id = n(10);
    let child_id = n(20);
    let parent = graph.add_node_with_id(
        parent_id,
        "https://example.test/start".into(),
        Point2D::new(0.0, 0.0),
    );
    graph.navigate_node(parent, "https://example.test/start", Kind::UrlTyped, 100, 1);
    let child = graph.add_node_with_id(
        child_id,
        "https://example.test/branch".into(),
        Point2D::new(10.0, 0.0),
    );
    graph.branch_history(child, parent);
    graph.navigate_node(child, "https://example.test/branch", Kind::TabSpawn, 200, 1);

    let trails = graph.navigation().trails();
    let child_trail = trails.get(&child_id.to_string()).expect("child trail");
    assert_eq!(child_trail.opened_by, Some(parent_id.to_string()));
    assert_eq!(
        child_trail.opened_from,
        Some(VisitRef {
            node_id: parent_id.to_string(),
            url: "https://example.test/start".into(),
            at_ms: 100,
        })
    );
}
