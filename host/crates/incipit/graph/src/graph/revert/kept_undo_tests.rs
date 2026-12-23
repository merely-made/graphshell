use super::tests::{add, id, relate, tag, title};
use super::*;
use crate::graph::{replay_captured_deltas, replay_captured_deltas_onto};

fn saved(change: &[CapturedDelta], before: &Graph) -> (Graph, KeptUndo) {
    let mut after = before.clone();
    replay_captured_deltas_onto(&mut after, change.iter().cloned());
    let undo = KeptUndo::of(change, before, &after);
    let text = serde_json::to_string(&undo).unwrap();
    (after, serde_json::from_str(&text).unwrap())
}

fn undone(live: &mut Graph, undo: &KeptUndo) -> Vec<Part> {
    let plan = undo.against(live);
    replay_captured_deltas_onto(live, plan.edits);
    plan.kept
}

#[test]
fn a_saved_undo_takes_back_the_change_and_nothing_else() {
    let before = replay_captured_deltas([add(1), title(1, "One")]);
    let change = [
        add(2),
        title(2, "Two"),
        title(1, "Changed"),
        tag(1, "new"),
        relate(2, 1),
    ];
    let (mut live, undo) = saved(&change, &before);
    replay_captured_deltas_onto(&mut live, [add(3)]);

    assert_eq!(undone(&mut live, &undo), []);
    assert!(live.get_node_by_id(id(2)).is_none());
    assert!(live.get_node_by_id(id(3)).is_some());
    let page = live.get_node_by_id(id(1)).unwrap().1;
    assert_eq!(page.title, "One");
    assert!(page.tags.is_empty());

    let again = undo.against(&live);
    assert!(
        again.edits.is_empty(),
        "nothing is taken back twice: {:?}",
        again.edits
    );
}

#[test]
fn what_changed_since_is_kept_and_named() {
    let before = replay_captured_deltas([add(1), title(1, "One")]);
    let (mut live, undo) = saved(&[title(1, "Script"), add(2), add(4)], &before);
    replay_captured_deltas_onto(
        &mut live,
        [title(1, "Mine"), tag(2, "keep"), add(3), relate(3, 4)],
    );

    let kept = undone(&mut live, &undo);
    assert_eq!(live.get_node_by_id(id(1)).unwrap().1.title, "Mine");
    assert!(live.get_node_by_id(id(2)).is_some() && live.get_node_by_id(id(4)).is_some());
    assert_eq!(kept.len(), 3, "{kept:?}");
}

#[test]
fn an_added_page_goes_even_after_loading_gave_it_a_title() {
    let (mut live, undo) = saved(&[add(2)], &Graph::new());
    replay_captured_deltas_onto(&mut live, [title(2, "Loaded")]);
    assert_eq!(undone(&mut live, &undo), []);
    assert!(live.get_node_by_id(id(2)).is_none());
}

#[test]
fn a_page_tagged_since_is_kept_whole() {
    let before = Graph::new();
    let change = [add(2), title(2, "Two")];
    let mut after = before.clone();
    replay_captured_deltas_onto(&mut after, change.iter().cloned());
    let key = after.get_node_by_id(id(2)).unwrap().0;
    let shown = {
        let mut made = after.clone();
        made.insert_node_tags(key, vec!["script".into()]);
        made
    };
    let resource = shown_resource(&shown, id(2)).unwrap();
    let change = [
        change.to_vec(),
        vec![
            CapturedDelta::ReplaySetResourceRecordById {
                resource_id: resource.to_string(),
                record: shown.resource_record(resource),
            },
            CapturedDelta::ReplaySetShownResourceById {
                surface_id: id(2).to_string(),
                resource_id: Some(resource.to_string()),
            },
        ],
    ]
    .concat();
    let (mut live, undo) = saved(&change, &before);
    let key = live.get_node_by_id(id(2)).unwrap().0;
    live.insert_node_tags(key, vec!["mine".into()]);

    assert_eq!(undone(&mut live, &undo), [Part::Node(id(2))]);
    assert_eq!(shown_resource(&live, id(2)), Some(resource));
    let tags = live
        .node_content_tags(live.get_node_by_id(id(2)).unwrap().0)
        .unwrap();
    assert!(tags.contains("mine"));

    let (mut live, undo) = saved(&change, &before);
    assert_eq!(undone(&mut live, &undo), []);
    assert!(live.get_node_by_id(id(2)).is_none() && live.resource_record(resource).is_none());
}
