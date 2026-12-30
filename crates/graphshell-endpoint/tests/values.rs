#![cfg(feature = "value-convert")]

use chirograph::{ContentHash, IntentResult, Revision, SceneEpoch};
use graphshell_endpoint::values::{Convert, projections, scenes, scores, sheets};
use sceno::*;

#[cfg(feature = "wrpc")]
mod wire {
    include!(concat!(env!("OUT_DIR"), "/data_rpc.rs"));
    use graphshell_endpoint::Cross;
    use wit_bindgen_wrpc::{
        bytes::BytesMut,
        wrpc_core::{self, Decode, Encode},
    };

    graphshell_endpoint::cross_scenes!(mere::script::scenes);
    graphshell_endpoint::cross_scores!(mere::script::scores);
    graphshell_endpoint::cross_sheets!(mere::script::sheets);
    graphshell_endpoint::cross_projections!(mere::script::projections);
    pub trait Roundtrip {
        fn roundtrip(self) -> Self;
    }
    fn through<T: Cross<U>, U: Cross<T> + Encode + Decode>(value: T) -> T {
        let mut bytes = BytesMut::new();
        wrpc_core::pack(value.cross(), &mut bytes).unwrap();
        wrpc_core::unpack::<U>(bytes).unwrap().cross()
    }
    macro_rules! route {
        ($($m:ident::$name:ident),*) => { $(
            impl Roundtrip for graphshell_endpoint::values::$m::$name {
                fn roundtrip(self) -> Self { through::<_,mere::script::$m::$name>(self) }
            }
        )* }
    }
    route!(
        scenes::Scene,
        scores::Score,
        sheets::Sheet,
        projections::ContentHash,
        projections::IntentResult
    );
}
#[cfg(not(feature = "wrpc"))]
mod wire {
    pub trait Roundtrip {}
    impl<T> Roundtrip for T {}
}

fn there_and_back<D, W>(value: D)
where
    D: Clone + PartialEq + std::fmt::Debug + Convert<W>,
    W: wire::Roundtrip + Convert<D> + serde::Serialize + serde::de::DeserializeOwned,
{
    let wit: W = value.clone().convert().unwrap();
    let wit: W = serde_json::from_slice(&serde_json::to_vec(&wit).unwrap()).unwrap();
    #[cfg(feature = "wrpc")]
    let wit = wit.roundtrip();
    assert_eq!(wit.convert().unwrap(), value);
}

fn arrangements() -> Vec<Arrangement> {
    vec![
        Arrangement::Spiral(Spiral::default()),
        Arrangement::Grid(Grid::default()),
        Arrangement::Geographic(Geographic::default()),
        Arrangement::Stack(Stack::default()),
        Arrangement::Penrose(Penrose {
            subdivision_count: SubdivisionCount::Explicit(3),
            ..Penrose::default()
        }),
        Arrangement::LSystem(LSystem {
            grammar: LSystemGrammar::Named("gosper".into()),
            iteration_depth: IterationDepth::Explicit(4),
            ..LSystem::default()
        }),
        Arrangement::Timeline(Timeline::default()),
        Arrangement::Kanban(Kanban {
            column_order: vec!["todo".into(), "done".into()],
            ..Kanban::default()
        }),
        Arrangement::Embedded(Embedded::default()),
        Arrangement::Radial(Radial::default()),
        Arrangement::Custom {
            id: "house.tree".into(),
            config: serde_json::json!({ "depth": [1, { "nested": null }] }),
        },
    ]
}

fn item(footprint: Footprint, placement: Placement, axis: Option<AxisValue>) -> ScoreItem {
    ScoreItem {
        source: SourceRef::new("fixture", "a"),
        ordinal: 7,
        footprint,
        representation: Representation::Open {
            kind: "event".into(),
        },
        placement,
        layer: -3,
        visible: true,
        axis,
        embedding: Some(Vec2::new(0.5, -0.5)),
        weight: None,
    }
}

#[test]
fn every_arrangement_crosses_in_a_score() {
    for arrangement in arrangements() {
        let mut score = Score::new(arrangement);
        score.frame = Some(Frame::Flow {
            origin: Vec2::new(1.0, 2.0),
            width: 90.0,
        });
        score.generation = u64::MAX;
        score.items = vec![
            item(Footprint::Point, Placement::Ordinal, None),
            item(
                Footprint::Circle { radius: 2.5 },
                Placement::Cell { column: -1, row: 2 },
                Some(AxisValue::Numeric(0.1)),
            ),
            item(
                Footprint::Path {
                    points: vec![Vec2::new(0.0, 1.0), Vec2::new(2.0, 3.0)],
                    width: 1.5,
                },
                Placement::Coordinate(Vec2::new(4.0, 5.0)),
                Some(AxisValue::Categorical("todo".into())),
            ),
        ];
        score.holds = vec![HeldPlacement::anchored(
            SourceRef::new("fixture", "a"),
            Vec2::new(9.0, 9.0),
        )];
        there_and_back::<_, scores::Score>(score);
    }
}

#[test]
fn a_newer_score_and_a_broken_config_are_refused() {
    let mut newer: scores::Score = Score::new(Arrangement::Grid(Grid::default()))
        .convert()
        .unwrap();
    newer.version = SCORE_VERSION + 1;
    let refused: Result<Score, String> = newer.convert();
    assert!(refused.unwrap_err().contains("newer"));

    let broken = scores::Arrangement::Custom(scores::CustomArrangement {
        id: "house.tree".into(),
        config: "{".into(),
    });
    let refused: Result<Arrangement, String> = broken.convert();
    assert!(refused.unwrap_err().contains("house.tree"));
}

#[test]
fn a_scene_with_every_table_filled_crosses() {
    let one = InstanceId(0);
    let mut scene = Scene::new();
    scene.frame = Some(SceneFrame {
        spec: Frame::Nested {
            bounds: Rect::new(Vec2::new(0.0, 0.0), Size2::new(10.0, 20.0)),
            transform: Transform2::IDENTITY,
        },
        space: Scene::WORLD,
    });
    scene.sources = vec![SourceRef::new("fixture", "a")];
    scene.backdrops = vec![Backdrop {
        source: SourceIx(0),
        space: Scene::WORLD,
        transform: Transform2::IDENTITY,
        footprint: Footprint::Polygon {
            points: vec![Vec2::new(1.0, 1.0)],
        },
        kind: "water".into(),
        visible: true,
        collidable: false,
    }];
    scene.items = vec![ProjectedItem {
        source: SourceIx(0),
        space: Scene::WORLD,
        transform: Transform2::IDENTITY,
        footprint: Footprint::Rect {
            size: Size2::new(3.0, 4.0),
        },
        representation: Representation::LivePane,
        layer: i16::MIN,
        visible: false,
        hit: Some(Footprint::Circle { radius: 1.0 }),
        channels: vec![("heat".into(), 0.25)],
    }];
    scene.relations = vec![RoutedRelation {
        form: RelationForm::MatrixCell,
        from: one,
        to: one,
        space: Scene::WORLD,
        points: vec![Vec2::new(0.0, 0.0)],
        kind: Some("cites".into()),
        weight: Some(2.0),
        link_key: Some(LinkKey {
            stratum: LinkStratum::Surface,
            first: "a".into(),
            second: "b".into(),
        }),
        marks: LinkMarks {
            forward: true,
            reverse: false,
            opposed: true,
        },
        strength: None,
    }];
    scene.relation_constraints = vec![RelationConstraintReport {
        constraint: RelationConstraint {
            id: "c".into(),
            from: one,
            to: one,
            form: RelationForm::Order,
        },
        honored: false,
        reason: "a cycle".into(),
    }];
    scene.arrangement_order = vec![one];
    scene.regions = vec![Region {
        members: vec![one],
        space: Scene::WORLD,
        contour: None,
        label: Some("all".into()),
        confidence: 0.75,
    }];
    scene.folds = vec![
        Fold {
            members: vec![one],
            stand_in: StandIn::Member(one),
            rule: Some(FoldRule::Descendants {
                root: one,
                family: "cites".into(),
                direction: FoldDirection::Incoming,
            }),
            boundary: Some(FoldBoundary {
                internal_relations: 2,
                bundles: vec![BoundaryBundle {
                    outside: one,
                    direction: FoldDirection::Outgoing,
                    family: None,
                    count: 3,
                }],
            }),
            label: None,
        },
        Fold {
            members: vec![],
            stand_in: StandIn::Summary {
                label: Some("rest".into()),
            },
            rule: Some(FoldRule::Selection),
            boundary: None,
            label: Some("rest".into()),
        },
    ];
    let held = HeldPlacement::pinned(SourceRef::new("fixture", "a"), Vec2::new(1.0, 2.0));
    scene.unmet_holds = vec![held.clone()];
    scene.honored_holds = vec![HonoredHold {
        instance: one,
        placement: held,
    }];
    there_and_back::<_, scenes::Scene>(scene);
}

#[test]
fn a_sheet_crosses_and_one_its_host_should_not_paint_is_refused() {
    use vector_sheet::*;
    let paint = Paint::with_alpha(Role::Accent, 0.5);
    let sheet = VectorSheet {
        width: 10.0,
        height: 20.0,
        ops: vec![
            Op::Fill {
                path: Path::rect(0.0, 0.0, 1.0, 2.0),
                rule: FillRule::EvenOdd,
                paint,
            },
            Op::Stroke {
                path: Path {
                    segs: vec![
                        Seg::Move(0.0, 1.0),
                        Seg::Quad(2.0, 3.0, 4.0, 5.0),
                        Seg::Cubic(6.0, 7.0, 8.0, 9.0, 10.0, 11.0),
                    ],
                },
                width: 1.5,
                cap: Cap::Square,
                join: Join::Bevel,
                paint,
            },
            Op::Text {
                x: 1.0,
                y: 2.0,
                size: 12.0,
                text: "é".into(),
                anchor: Anchor::Middle,
                face: Face::Mono,
                paint,
            },
        ],
    };
    there_and_back::<_, sheets::Sheet>(sheet.clone());
    let mut wit: sheets::Sheet = sheet.convert().unwrap();
    wit.width = f32::NAN;
    let refused: Result<VectorSheet, String> = wit.convert();
    assert!(refused.is_err());
}

#[test]
fn addresses_and_stale_answers_cross() {
    let address = ContentHash(std::array::from_fn(|i| i as u8));
    let words: projections::ContentHash = address.convert().unwrap();
    assert_eq!(words.a, 0x0706_0504_0302_0100, "little-endian words");
    there_and_back::<_, projections::ContentHash>(address);
    there_and_back::<_, projections::IntentResult>(IntentResult::Rejected {
        reason: "no".into(),
    });
    there_and_back::<_, projections::IntentResult>(IntentResult::stale(
        SceneEpoch(1),
        Revision(u64::MAX),
    ));
}
