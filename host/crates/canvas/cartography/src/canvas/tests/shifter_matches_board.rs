//! A `Shifter` against the `PhysicsBoard` it replaces, bit for bit. Goes when the board goes.

use sceneshifter::{BodyId, BodySource, Roles, Shifter};
use sceno::{
    Footprint, InstanceId, ProjectedItem, RoutedRelation, Scene, Size2, SourceRef, Transform2,
};
use scenotime::{Revision, SceneEpoch, SceneSnapshot, SceneTables};
use seiche::{Axes, PhysicsComposition, Role, RoleTable};

use crate::canvas::actions::{ArrangementAction, PermittedActions};
use crate::canvas::dynamics_spec::{DynamicsSpec, running_node};
use crate::canvas::scene_motion::{scene_actions, scene_forces};
use crate::canvas::{
    BoardItem, CANVAS_PHYSICS_LAWS, CANVAS_PHYSICS_OVERLAYS, PhysicsBoard, PhysicsChoice,
    PhysicsLaw, PhysicsOverlay,
};

const COUNT: u32 = 23;

fn place(index: u32) -> (f32, f32) {
    let nudge = |salt: u32| ((index * salt) % 13) as f32 - 6.0;
    (
        (index % 5) as f32 * 47.0 + nudge(7),
        (index / 5) as f32 * 39.0 + nudge(11),
    )
}

fn pairs() -> Vec<(u32, u32)> {
    (1..COUNT)
        .map(|i| ((i * 7 / 11) % i, i))
        .chain([(2, 19), (4, 17)])
        .collect()
}

struct Sites;
impl BodySource for Sites {
    fn group(&self, body: BodyId) -> Option<String> {
        match body {
            BodyId::Item(id) => Some(site(id.0)),
            BodyId::Fold(_) => None,
        }
    }
}

fn site(index: u32) -> String {
    format!("site{}", index % 4)
}

fn tables() -> SceneTables {
    let mut scene = Scene::new();
    for index in 0..COUNT {
        let (x, y) = place(index);
        let source = scene.intern_source(SourceRef::new("test", format!("s{index}")));
        scene.items.push(ProjectedItem {
            source,
            space: Scene::WORLD,
            transform: Transform2::translation(x, y),
            footprint: Footprint::Rect {
                size: Size2::new(20.0, 20.0),
            },
            representation: sceno::Representation::Card,
            layer: 0,
            visible: true,
            hit: None,
            channels: Vec::new(),
        });
    }
    for (from, to) in pairs() {
        scene.relations.push(RoutedRelation {
            form: sceno::RelationForm::Stroke,
            from: InstanceId(from),
            to: InstanceId(to),
            space: Scene::WORLD,
            points: Vec::new(),
            kind: None,
            weight: None,
            link_key: None,
            marks: sceno::LinkMarks::default(),
            strength: None,
        });
    }
    SceneSnapshot::from_dense(SceneEpoch(1), Revision(1), scene)
        .unwrap()
        .tables
}

fn board(stage: &DynamicsSpec, role: Role, encoded: Axes) -> PhysicsBoard {
    let mut board = PhysicsBoard::new();
    board.set_stage(stage).unwrap();
    board.set_roles(RoleTable::uniform(role));
    board.set_encoded_axes(encoded);
    board.sync(
        (0..COUNT)
            .map(|i| BoardItem {
                id: i.to_string(),
                slot: place(i),
                site: site(i),
            })
            .collect(),
    );
    board.set_links(
        pairs()
            .into_iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect(),
    );
    board
}

fn shifter(stage: &DynamicsSpec, role: Role, encoded: Axes) -> Shifter {
    let mut shifter = Shifter::default();
    shifter.set_forces(Some(scene_forces(stage).unwrap()));
    shifter.set_roles(Roles::uniform(role));
    shifter.set_encoded_axes(encoded);
    shifter.bind(SceneEpoch(1), &tables(), &Sites);
    shifter
}

fn differ(board: &PhysicsBoard, shifter: &Shifter) -> Option<(u32, (f32, f32), (f32, f32))> {
    (0..COUNT).find_map(|i| {
        let a = board.position(&i.to_string()).unwrap();
        let b = shifter.body_position(BodyId::Item(InstanceId(i))).unwrap();
        ((a.0.to_bits(), a.1.to_bits()) != (b.x.to_bits(), b.y.to_bits())).then_some((
            i,
            a,
            (b.x, b.y),
        ))
    })
}

fn compare(
    name: &str,
    stage: &DynamicsSpec,
    role: Role,
    encoded: Axes,
    dragged: bool,
) -> Result<(), String> {
    let (a, b) = (board(stage, role, encoded), shifter(stage, role, encoded));
    run(name, a, b, role, encoded, dragged)
}

fn run(
    name: &str,
    mut a: PhysicsBoard,
    mut b: Shifter,
    role: Role,
    encoded: Axes,
    dragged: bool,
) -> Result<(), String> {
    let mut moved = false;
    for frame in 0..500u32 {
        if dragged && frame == 40 {
            // The shifter leaves permission to its caller.
            let actions = scene_actions(role, encoded, &PermittedActions::all());
            assert_eq!(a.advertised_actions("3"), actions);
            let may = ArrangementAction::Drag.advertised_in(&actions);
            assert_eq!(
                a.drag_start("3"),
                may && b.grab(BodyId::Item(InstanceId(3)))
            );
        }
        if dragged && (41..60).contains(&frame) {
            let to = (frame as f32 * 5.0, 30.0 - frame as f32);
            a.drag_move(to.0, to.1);
            b.carry(sceno::Vec2::new(to.0, to.1));
        }
        if dragged && frame == 61 {
            a.drag_end();
            b.drop_grabbed();
        }
        let (x, y) = (a.tick(), b.advance());
        if let Some(at) = differ(&a, &b) {
            return Err(format!(
                "{name} {role:?} {encoded:?} drag={dragged} frame {frame}: {at:?}"
            ));
        }
        if x != y {
            return Err(format!(
                "{name} {role:?} {encoded:?} drag={dragged} frame {frame}: moving {x} against {y}"
            ));
        }
        moved |= (0..COUNT).any(|i| a.position(&i.to_string()).unwrap() != place(i));
    }
    println!("same: {name} {role:?} {encoded:?} drag={dragged} moved={moved}");
    Ok(())
}

#[test]
fn a_shifter_repeats_the_board_bit_for_bit() {
    let x = Axes { x: true, y: false };
    let mut stages: Vec<(String, DynamicsSpec)> = CANVAS_PHYSICS_LAWS
        .iter()
        .map(|(id, label)| {
            let law = PhysicsLaw::parse(id).unwrap();
            (
                label.to_string(),
                PhysicsChoice {
                    law,
                    ..PhysicsChoice::default()
                }
                .into_spec(),
            )
        })
        .collect();
    assert_eq!(stages.len(), 12);
    for (id, label) in CANVAS_PHYSICS_OVERLAYS {
        let overlays = vec![PhysicsOverlay::parse(id).unwrap()];
        stages.push((
            format!("Springs+{label}"),
            PhysicsChoice {
                overlays,
                ..PhysicsChoice::default()
            }
            .into_spec(),
        ));
    }
    let mix = PhysicsComposition::Mix(vec![(PhysicsLaw::Springs, 1.0), (PhysicsLaw::Charge, 0.5)]);
    if let Ok(node) = running_node(PhysicsLaw::Springs, Some(&mix), &[]) {
        stages.push(("Mix".into(), DynamicsSpec::new(node)));
    }
    // Four at a time, to leave the suite's timing tests room.
    let failures: Vec<String> = std::thread::scope(|scope| {
        let runs: Vec<_> = stages
            .chunks(stages.len().div_ceil(4))
            .map(|part| {
                scope.spawn(move || {
                    let mut failures = Vec::new();
                    for (name, stage) in part {
                        for role in [Role::Seeded, Role::Anchored, Role::Pinned] {
                            for encoded in [Axes::NONE, x, Axes::BOTH] {
                                for dragged in [false, true] {
                                    failures
                                        .extend(compare(name, stage, role, encoded, dragged).err());
                                }
                            }
                        }
                    }
                    failures
                })
            })
            .collect();
        runs.into_iter()
            .flat_map(|run| run.join().unwrap())
            .collect()
    });
    for why in &failures {
        println!("DIFFERS {why}");
    }
    assert!(
        failures.is_empty(),
        "{} of {} differ",
        failures.len(),
        stages.len() * 18
    );
}

/// The comparison sees another law, and one missing link.
#[test]
fn the_comparison_notices_a_difference() {
    let spec = |law| {
        PhysicsChoice {
            law,
            ..PhysicsChoice::default()
        }
        .into_spec()
    };
    let (springs, charge) = (spec(PhysicsLaw::Springs), spec(PhysicsLaw::Charge));
    let (role, none) = (Role::Seeded, Axes::NONE);
    let other_law = run(
        "control",
        board(&springs, role, none),
        shifter(&charge, role, none),
        role,
        none,
        false,
    );
    assert!(other_law.is_err());
    let mut fewer = board(&springs, role, none);
    let links = pairs().into_iter().skip(1);
    fewer.set_links(links.map(|(a, b)| (a.to_string(), b.to_string())).collect());
    assert!(
        run(
            "control",
            fewer,
            shifter(&springs, role, none),
            role,
            none,
            false
        )
        .is_err()
    );
}

/// A law that rests, set after one that never does: frames until each stops, up to a limit.
#[test]
fn a_resting_law_after_one_that_never_rests() {
    let spec = |law| {
        PhysicsChoice {
            law,
            ..PhysicsChoice::default()
        }
        .into_spec()
    };
    let resting = spec(PhysicsLaw::Springs);
    for (id, label) in CANVAS_PHYSICS_LAWS {
        let law = PhysicsLaw::parse(id).unwrap();
        let first = spec(law);
        let (mut a, mut b) = (
            board(&first, Role::Seeded, Axes::NONE),
            shifter(&first, Role::Seeded, Axes::NONE),
        );
        for _ in 0..10 {
            a.tick();
            b.advance();
        }
        a.set_stage(&resting).unwrap();
        b.set_forces(Some(scene_forces(&resting).unwrap()));
        let a = (0..2_000).find(|_| !a.tick());
        let b = (0..2_000).find(|_| !b.advance());
        println!("rests: {label} then Springs, board {a:?}, shifter {b:?}");
        assert!(b.is_some(), "{label}: the shifter never rested");
    }
}
