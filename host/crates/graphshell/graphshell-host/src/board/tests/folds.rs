use super::*;
use graphshell_endpoint::{ProjectionCatalog, ProjectionSource};
use sceno::{Fold, RoutedRelation, Scene};

fn mounted(cards: usize) -> MountedScene {
    let mut endpoint = LiveEndpoint::new();
    for _ in 1..cards {
        endpoint.append();
    }
    let snapshot = endpoint
        .snapshot(endpoint.describe().projections[0].request.clone())
        .unwrap();
    let mut client = ClientState::default();
    client.apply_snapshot(snapshot.clone()).unwrap();
    client.mounted(&snapshot.session).unwrap().clone()
}

fn relate(scene: &mut MountedScene, from: u32, to: u32, kind: &str) {
    let points = vec![Default::default(), Default::default()];
    scene.scene.tables.relations.push(Some(RoutedRelation {
        form: Default::default(),
        from: InstanceId(from),
        to: InstanceId(to),
        space: Scene::WORLD,
        points,
        kind: Some(kind.into()),
        weight: None,
        link_key: None,
        marks: Default::default(),
        strength: None,
    }));
}

fn ids(scene: &BoardScene) -> Vec<&str> {
    scene.cards.iter().map(|card| card.id.as_str()).collect()
}

#[test]
fn relations_become_edges_between_drawn_cards() {
    let mut scene = mounted(3);
    relate(&mut scene, 0, 1, "route");
    relate(&mut scene, 1, 2, "kin");
    let board = board_scene(&scene);
    assert_eq!(board.relations.len(), 2);
    assert_eq!(board.drawn_relations(), 2);
    assert_eq!(board.relations[0].kind.as_deref(), Some("route"));
}

#[test]
fn a_fold_hides_its_members_and_its_stand_in_carries_the_count() {
    let mut scene = mounted(5);
    relate(&mut scene, 2, 3, "resides");
    relate(&mut scene, 1, 2, "kin");
    scene.scene.tables.folds.push(Some(Fold {
        members: vec![InstanceId(0), InstanceId(1), InstanceId(2)],
        stand_in: StandIn::Member(InstanceId(0)),
        rule: None,
        boundary: None,
        label: Some("site 0's residents".into()),
    }));
    let board = board_scene(&scene);
    assert_eq!(
        ids(&board),
        vec!["0", "3", "4"],
        "hidden members are left out"
    );
    assert_eq!(board.cards[0].folded, 2);
    assert!(board.cards[0].labelled().ends_with(" +2"));
    assert_eq!(board.relations.len(), 1);
    assert_eq!(
        (
            board.relations[0].from.as_str(),
            board.relations[0].to.as_str()
        ),
        ("0", "3")
    );
    scene.scene.tables.folds.clear();
    let unfolded = board_scene(&scene);
    assert_eq!(unfolded.cards.len(), 5);
    assert_eq!(unfolded.relations.len(), 2);
    assert!(unfolded.cards.iter().all(|card| card.folded == 0));
}

#[test]
fn a_summary_fold_draws_one_body_for_all_its_members() {
    let mut scene = mounted(4);
    scene.scene.tables.folds.push(Some(Fold {
        members: vec![InstanceId(1), InstanceId(2), InstanceId(3)],
        stand_in: StandIn::Summary {
            label: Some("three".into()),
        },
        rule: None,
        boundary: None,
        label: None,
    }));
    let board = board_scene(&scene);
    assert_eq!(ids(&board), vec!["0", "fold:0"]);
    assert_eq!(board.cards[1].labelled(), "three +3");
}

#[test]
fn nested_space_places_the_card_and_its_fold_in_world_coordinates() {
    let mut mount = mounted(2);
    let tables = &mut mount.scene.tables;
    let nested = sceno::SpaceId(tables.spaces.len() as u32);
    tables.spaces.push(Some(sceno::Space {
        parent: Some(Scene::WORLD),
        transform: sceno::Transform2::translation(100.0, 50.0),
        name: None,
    }));
    for (i, item) in tables.items.iter_mut().flatten().enumerate() {
        item.space = nested;
        item.transform = sceno::Transform2::translation(10.0 + i as f32 * 40.0, 20.0);
    }
    assert_eq!(board_scene(&mount).cards[0].slot, (110.0, 70.0));
    mount.scene.tables.folds.push(Some(Fold {
        members: vec![InstanceId(0), InstanceId(1)],
        stand_in: StandIn::Summary { label: None },
        label: None,
        rule: None,
        boundary: None,
    }));
    assert_eq!(board_scene(&mount).cards[0].slot, (130.0, 70.0));
}

fn camera_fit() -> BoardFit {
    BoardFit::new(24., 24., 24., 24.)
}

#[test]
fn remote_paint_pick_and_accessibility_agree_across_scales() {
    use scenery::{Button, Input, Key, PointerKind};
    let mount = mounted(2);
    let mut remote = RemoteBoard::new();
    remote.sync_reading(Some(&mount), Some(1), Some("source"));
    let fit = camera_fit();
    let mut stale = None;
    for density in [0.75f32, 1., 1.5, 2.] {
        let size = ((800. * density) as u32, (600. * density) as u32);
        let stamp = remote.present(size.0, size.1, fit);
        let cards = remote.semantic_cards(size.0, size.1, fit);
        let (key, _, [x, y, w, h]) = cards[0];
        let at = sceno::Vec2::new(x + w / 2., y + h / 2.);
        let scene = remote.scene().paint(remote.board(), size.0, size.1, fit);
        let matches = |x: f32| {
            scene.ops.iter().any(|op| {
                matches!(op,netrender::SceneOp::Rect(r)
            if (r.x0-x).abs()<0.01 && (r.y0-y).abs()<0.01
            && (r.x1-x-w).abs()<0.01 && (r.y1-y-h).abs()<0.01)
            })
        };
        assert!(matches(x));
        assert!(!matches(x + 3.));
        let down = Input::Down {
            pointer: 1,
            kind: PointerKind::Mouse,
            button: Button::Left,
            at,
            held: Default::default(),
            time: 10,
        };
        if let Some(old) = stale {
            assert!(remote.input(old, size, fit, &down).is_err());
        }
        remote.input(stamp, size, fit, &down).unwrap();
        remote
            .input(
                stamp,
                size,
                fit,
                &Input::Up {
                    pointer: 1,
                    at,
                    held: Default::default(),
                    time: 20,
                },
            )
            .unwrap();
        assert_eq!(remote.focused_card(), Some(key.to_string().as_str()));
        let events = remote
            .input(
                stamp,
                size,
                fit,
                &Input::Key {
                    key: Key::Next,
                    held: Default::default(),
                },
            )
            .unwrap();
        assert!(events.iter().any(|e| matches!(e, BoardEvent::Focused(_))));
        stale = Some(stamp);
    }
}

#[test]
fn sparse_summary_and_card_do_not_share_an_access_key() {
    let mut mount = mounted(3);
    mount.scene.tables.folds.push(Some(Fold {
        members: vec![InstanceId(0), InstanceId(2)],
        stand_in: StandIn::Summary {
            label: Some("summary".into()),
        },
        label: None,
        rule: None,
        boundary: None,
    }));
    let mut board = RemoteBoard::new();
    board.sync_reading(Some(&mount), Some(1), Some("one"));
    let keys: std::collections::BTreeSet<_> = board
        .semantic_cards(800, 600, camera_fit())
        .into_iter()
        .map(|(key, _, _)| key)
        .collect();
    assert_eq!(keys, std::collections::BTreeSet::from([1, 2_u64 << 32]));
}

#[test]
fn an_epoch_change_keeps_only_unambiguous_focus() {
    let mut mount = mounted(2);
    let mut board = RemoteBoard::new();
    // LiveEndpoint::append deliberately gives both cards the same source.
    board.sync_reading(Some(&mount), Some(1), Some("one"));
    board.set_focus(Some("0"));
    mount.scene.epoch.0 += 1;
    let tables = &mut mount.scene.tables;
    let second = sceno::SourceIx(tables.sources.len() as u32);
    tables
        .sources
        .push(Some(sceno::SourceRef::new("live.graphshell", "card:1")));
    tables.items[1].as_mut().unwrap().source = second;
    board.sync_reading(Some(&mount), Some(1), Some("one"));
    assert_eq!(board.focused_card(), None, "ambiguous before");
    board.set_focus(Some("0"));
    mount.scene.epoch.0 += 1;
    mount.scene.tables.items.swap(0, 1);
    board.sync_reading(Some(&mount), Some(1), Some("one"));
    assert_eq!(board.focused_card(), Some("1"));
    mount.scene.epoch.0 += 1;
    let mut duplicate = mount.scene.tables.items[1].clone().unwrap();
    duplicate.visible = false;
    mount.scene.tables.items.push(Some(duplicate));
    mount.scene.tables.item_order.push(Some(2));
    board.sync_reading(Some(&mount), Some(1), Some("one"));
    assert_eq!(board.focused_card(), None);
}

#[test]
fn a_remote_drag_moves_only_the_grabbed_card_and_cancel_restores_it() {
    use scenery::{Button, Input, PointerKind};
    let mount = mounted(2);
    let mut remote = RemoteBoard::new();
    remote.sync_reading(Some(&mount), Some(1), Some("source"));
    let fit = camera_fit();
    let size = (800, 600);
    let stamp = remote.present(size.0, size.1, fit);
    let before = remote.semantic_cards(size.0, size.1, fit);
    let (id, _, [x, y, w, h]) = before[0];
    let at = sceno::Vec2::new(x + w / 2., y + h / 2.);
    remote
        .input(
            stamp,
            size,
            fit,
            &Input::Down {
                pointer: 4,
                kind: PointerKind::Mouse,
                button: Button::Left,
                at,
                held: Default::default(),
                time: 1,
            },
        )
        .unwrap();
    let events = remote
        .input(
            stamp,
            size,
            fit,
            &Input::Move {
                pointer: 4,
                at: sceno::Vec2::new(at.x + 20., at.y + 8.),
                held: Default::default(),
            },
        )
        .unwrap();
    assert!(
        events.contains(&BoardEvent::MoveStarted(id.to_string())),
        "{events:?}"
    );
    let during = remote.semantic_cards(size.0, size.1, fit);
    assert!((during[0].2[0] - x - 20.).abs() < 0.01);
    assert_eq!(before[1], during[1]);
    let moved = remote.present(size.0, size.1, fit);
    assert_ne!(stamp, moved);
    let events = remote
        .input(moved, size, fit, &Input::Cancel { pointer: 4 })
        .unwrap();
    assert_eq!(events, [BoardEvent::Cancelled]);
    assert_eq!(remote.semantic_cards(size.0, size.1, fit), before);
}

#[test]
fn a_release_between_paints_uses_the_displayed_frame_and_a_replaced_scope_does_not() {
    use scenery::{Button, Input, PointerKind};
    let mount = mounted(2);
    let mut remote = RemoteBoard::new();
    remote.sync_reading(Some(&mount), Some(1), Some("first"));
    let fit = camera_fit();
    let size = (800, 600);
    let stamp = remote.present(size.0, size.1, fit);
    let (id, _, [x, y, w, h]) = remote.semantic_cards(size.0, size.1, fit)[0];
    let at = sceno::Vec2::new(x + w * 0.5, y + h * 0.5);
    let down = Input::Down {
        pointer: 7,
        kind: PointerKind::Mouse,
        button: Button::Left,
        at,
        held: Default::default(),
        time: 1,
    };
    assert!(remote.input(stamp, (1024, 768), fit, &down).is_err());
    remote.input(stamp, size, fit, &down).unwrap();
    let at = sceno::Vec2::new(at.x + 30., at.y + 11.);
    remote
        .input(
            stamp,
            size,
            fit,
            &Input::Move {
                pointer: 7,
                at,
                held: Default::default(),
            },
        )
        .unwrap();
    let up = Input::Up {
        pointer: 7,
        at,
        held: Default::default(),
        time: 40,
    };
    let events = remote.input(stamp, size, fit, &up).unwrap();
    assert!(
        events.contains(&BoardEvent::MoveEnded(id.to_string())),
        "{events:?}"
    );
    remote.sync_reading(Some(&mount), Some(1), Some("second"));
    assert!(remote.input(stamp, size, fit, &down).is_err());
    assert_ne!(stamp, remote.present(size.0, size.1, fit));
}

#[test]
fn converting_a_wheel_request_to_a_board_fit_preserves_the_pointer_anchor() {
    let mount = mounted(2);
    let mut remote = RemoteBoard::new();
    remote.sync_reading(Some(&mount), Some(1), Some("source"));
    let fit = camera_fit().camera(1.4, (17., -11.));
    let size = (801, 605);
    let stamp = remote.present(size.0, size.1, fit);
    let at = sceno::Vec2::new(291., 209.);
    let before = remote
        .scene()
        .view_transform(remote.board(), 801., 605., fit);
    let events = remote
        .input(
            stamp,
            size,
            fit,
            &scenery::Input::Wheel {
                at,
                delta: sceno::Vec2::new(0., -70.),
                held: Default::default(),
            },
        )
        .unwrap();
    let [BoardEvent::Camera(cam)] = events.as_slice() else {
        panic!("{events:?}")
    };
    let next = remote.scene().camera_fit(remote.board(), size, fit, *cam);
    let after = remote
        .scene()
        .view_transform(remote.board(), 801., 605., next);
    assert!(after.scale > before.scale);
    let (x, y) = after.to_viewport((
        (at.x - before.origin.0) / before.scale,
        (at.y - before.origin.1) / before.scale,
    ));
    assert!((x - at.x).abs() < 0.01 && (y - at.y).abs() < 0.01);
}
