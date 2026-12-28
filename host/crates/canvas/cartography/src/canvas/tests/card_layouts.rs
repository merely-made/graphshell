//! The original board's Windows position digests, recorded before its removal.
use crate::canvas::dynamics_spec::DynamicsSpec;
use crate::canvas::scene_motion::scene_forces;
use crate::canvas::{CANVAS_PHYSICS_LAWS, PhysicsChoice, PhysicsLaw};
use sceneshifter::{BodyId, BodySource, Roles, Shifter};
use sceno::{
    Footprint, InstanceId, ProjectedItem, RoutedRelation, Scene, Size2, SourceRef, Transform2,
};
use scenotime::{Revision, SceneEpoch, SceneSnapshot, SceneTables};
use seiche::{Axes, Role};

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

fn shifter(stage: &DynamicsSpec, role: Role, encoded: Axes) -> Shifter {
    let mut shifter = Shifter::default();
    shifter.set_forces(Some(scene_forces(stage).unwrap()));
    shifter.set_roles(Roles::uniform(role));
    shifter.set_encoded_axes(encoded);
    shifter.bind(SceneEpoch(1), &tables(), &Sites);
    shifter
}

#[cfg(target_os = "windows")]
const RECORDED: &[(&str, u64)] = &[
    ("spring.rapier", 0xcc31afd76e064904),
    ("charge.barnes-hut", 0x1384dd760326128f),
    ("stress.kamada-kawai", 0xff1ab1b01edcb1d2),
    ("energy.linlog", 0xfa166cdec2ef20aa),
    ("orbit.gravity", 0x0a5cfe2f81001ee0),
    ("kinds.particle-life", 0x73a85ddb9077a9e0),
    ("flock.boids", 0xb87538fb7b84604e),
    ("sync.kuramoto", 0xc18a8b13224d7427),
    ("flow.magnetic", 0xa9d8af7426d75001),
    ("anneal.davidson-harel", 0x0df51ce9bf473854),
    ("still.default", 0xe93f513f24245796),
    ("density.gastner-newman", 0x07f09a2387f27855),
];

fn digest(stage: &DynamicsSpec) -> u64 {
    let mut host = shifter(stage, Role::Seeded, Axes::NONE);
    let mut digest = 0xcbf2_9ce4_8422_2325u64;
    for _ in 0..500 {
        host.advance();
        for i in 0..COUNT {
            let at = host.body_position(BodyId::Item(InstanceId(i))).unwrap();
            for byte in at.x.to_le_bytes().into_iter().chain(at.y.to_le_bytes()) {
                digest = (digest ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
            }
        }
    }
    digest
}

#[test]
fn every_law_repeats_its_card_layout() {
    assert_eq!(CANVAS_PHYSICS_LAWS.len(), 12);
    let mut seen = std::collections::HashSet::new();
    for (id, _) in CANVAS_PHYSICS_LAWS {
        let stage = PhysicsChoice {
            law: PhysicsLaw::parse(id).unwrap(),
            ..Default::default()
        }
        .into_spec();
        let actual = digest(&stage);
        #[cfg(target_os = "windows")]
        let expected = RECORDED.iter().find(|(name, _)| name == id).unwrap().1;
        #[cfg(not(target_os = "windows"))]
        let expected = digest(&stage);
        assert_eq!(actual, expected, "{id}");
        seen.insert(actual);
    }
    assert!(seen.len() > 1, "changing the law must change the record");
}
