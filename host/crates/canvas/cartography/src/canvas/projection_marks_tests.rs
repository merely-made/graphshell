use super::*;
use layout_dom_api::{LayoutDom, LocalName, Namespace};
use scenograph::presentation::{Body, Extent, Material, NodeMark, Paint, Silhouette};
use scenograph::{
    Arrangement, Channel, Encoding, Interaction, ProjectionDefinition, Provenance, Reading,
    SourceBinding,
};
use scenomise::projection::{
    ItemSizes, ProjectionCompiler, ProjectionDataset, ProjectionFieldType, ProjectionOccurrence,
    ProjectionValue,
};
use std::collections::BTreeMap;

fn compiled(canvas: &Canvas, key: NodeKey) -> CompiledProjection {
    compile_rows(canvas, key, &["one"])
}

fn compile_rows(canvas: &Canvas, key: NodeKey, names: &[&str]) -> CompiledProjection {
    let id = canvas.graph().get_node(key).unwrap().id;
    let source = SourceBinding {
        authority: "fixture".into(),
        domain: "graph".into(),
        resource: "marks".into(),
    };
    let dataset = ProjectionDataset {
        source: source.clone(),
        revision: "one".into(),
        fields: BTreeMap::from([
            ("id".into(), ProjectionFieldType::Text),
            ("label".into(), ProjectionFieldType::Text),
            ("x".into(), ProjectionFieldType::Number),
            ("y".into(), ProjectionFieldType::Number),
        ]),
        occurrences: names
            .iter()
            .map(|&name| {
                ProjectionOccurrence::new(
                    name,
                    sceno::SourceRef::new(crate::MERE_GRAPH_ADAPTER, id.to_string()),
                    BTreeMap::from([
                        ("id".into(), ProjectionValue::Text(name.into())),
                        (
                            "label".into(),
                            ProjectionValue::Text(format!("Event {name}")),
                        ),
                        (
                            "x".into(),
                            ProjectionValue::Number(if name == "two" { 160.0 } else { 0.0 }),
                        ),
                        ("y".into(), ProjectionValue::Number(0.0)),
                    ]),
                )
            })
            .collect(),
    };
    let recipe = ProjectionDefinition {
        id: "marks".into(),
        label: "Marks".into(),
        source,
        reading: Reading {
            key: "id".into(),
            ..Default::default()
        },
        encoding: Encoding {
            x: Channel::Field("x".into()),
            y: Channel::Field("y".into()),
            label: Some(Channel::Field("label".into())),
            color: None,
        },
        arrangement: Arrangement {
            direction: "coordinates".into(),
            ..Default::default()
        },
        interaction: Interaction {
            pan: false,
            zoom: false,
            ..Default::default()
        },
        appearance: scenograph::Appearance {
            realization: "canvas".into(),
            title: "Marks".into(),
            theme: "slate".into(),
        },
        provenance: Provenance {
            author: "fixture".into(),
            source_revision: Some("one".into()),
            ..Default::default()
        },
        marks: scenograph::MarkSlots {
            node: Some(NodeMark {
                body: Body::Silhouette(Silhouette::Diamond),
                paint: Paint::Bare,
                material: Some(Material {
                    restitution: 0.2,
                    friction: 0.4,
                    density: 1.5,
                }),
                ..NodeMark::new(
                    sceno::Representation::Glyph,
                    [Extent::Measured, Extent::Assigned],
                )
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    ProjectionCompiler::new(ItemSizes {
        card: sceno::Size2::new(40.0, 40.0),
    })
    .compile(&recipe, &dataset)
    .unwrap()
}

#[test]
fn compiled_recipe_marks_reach_paint_picking_colliders_and_material() {
    let mut canvas = Canvas::new();
    let key = canvas.visit("https://event.example");
    let projection = compiled(&canvas, key);
    canvas.set_compiled_projection(&projection).unwrap();
    assert_eq!(canvas.node_shape(key), Silhouette::Diamond);
    assert_eq!(canvas.node_face(key), Paint::Bare);
    assert_eq!(canvas.node_material(key).density, 1.5);
    assert!(
        matches!(canvas.node_collider(key), seiche::NodeCollider::Hull { points, .. } if points.len() == 4)
    );
    canvas.frame(800, 600);
    let body = canvas.node_billboard(key).unwrap();
    let side = body.local_side * body.zoom;
    let corner = body.center + euclid::default::Vector2D::new(0.44 * side, 0.44 * side);
    assert!(!body.contains_screen(corner));
    assert!(body.contains_screen(body.center));
    let node = canvas.gnode_of[&key];
    let classes = canvas
        .node_document
        .dom()
        .attribute(node, &Namespace::from(""), &LocalName::from("class"))
        .unwrap();
    assert!(classes.contains("diamond"));
    canvas.set_projection_score(None);
    assert!(canvas.projection_mark(key).is_none());
    assert_eq!(canvas.node_shape(key), Silhouette::Square);
    assert_eq!(canvas.node_material(key), seiche::NodeMaterial::default());
}

#[test]
fn failed_rebinding_is_atomic_and_graph_replacement_clears_marks() {
    let mut canvas = Canvas::new();
    let key = canvas.visit("https://event.example");
    let mut projection = compiled(&canvas, key);
    canvas.set_compiled_projection(&projection).unwrap();
    projection.node_marks.clear();
    assert!(canvas.set_compiled_projection(&projection).is_err());
    assert_eq!(canvas.node_shape(key), Silhouette::Diamond);
    let id = canvas.graph().get_node(key).unwrap().id;
    canvas.set_node_face(id, Paint::Derived);
    assert_eq!(canvas.node_face(key), Paint::Derived);
    canvas.clear_node_face(id);
    assert_eq!(canvas.node_face(key), Paint::Bare);
    canvas.set_graph(Graph::new());
    assert!(canvas.projection_marks.is_empty());
}

#[test]
fn live_rule_marks_override_recipe_marks_and_clear_atomically() {
    let mut canvas = Canvas::new();
    let key = canvas.visit("https://event.example");
    let id = canvas.graph().get_node(key).unwrap().id;
    let projection = compiled(&canvas, key);
    canvas.set_compiled_projection(&projection).unwrap();
    let epoch = canvas.graph_view_epoch();
    let mark = NodeMark {
        body: Body::Silhouette(Silhouette::Hexagon),
        paint: Paint::Derived,
        ..NodeMark::new(sceno::Representation::Glyph, [Extent::Measured])
    };
    assert!(Canvas::supports_node_rule_mark(&NodeMark {
        paint: Paint::Open {
            kind: "portrait".into()
        },
        ..mark.clone()
    }));
    let marks = HashMap::from([(id, mark.clone())]);
    assert!(
        canvas
            .set_node_rule_presentation(epoch, HashMap::new(), marks.clone())
            .unwrap()
    );
    assert_eq!(canvas.node_shape(key), Silhouette::Hexagon);
    assert_eq!(canvas.node_face(key), Paint::Derived);
    assert_eq!(canvas.node_material(key), seiche::NodeMaterial::default());
    assert!(
        !canvas
            .set_node_rule_presentation(epoch, HashMap::new(), marks.clone())
            .unwrap()
    );
    assert!(
        canvas
            .set_node_rule_presentation(epoch.wrapping_add(1), HashMap::new(), HashMap::new())
            .is_err()
    );
    let rungs = HashMap::from([(id, sceno::Representation::Card)]);
    assert!(
        canvas
            .set_node_rule_presentation(epoch, rungs, marks)
            .is_err()
    );
    assert_eq!(canvas.node_shape(key), Silhouette::Hexagon);
    canvas
        .set_node_rule_representations(epoch, HashMap::new())
        .unwrap();
    assert_eq!(canvas.node_shape(key), Silhouette::Diamond);
    assert_eq!(canvas.node_face(key), Paint::Bare);
    assert_eq!(canvas.node_material(key).density, 1.5);
    canvas.set_layout_strategy(Some("partition.default".into()));
    assert!(
        canvas
            .set_node_rule_presentation(epoch, HashMap::new(), HashMap::from([(id, mark)]),)
            .is_err()
    );
    assert_eq!(canvas.node_shape(key), Silhouette::Diamond);
}

#[test]
fn explicit_mark_silhouettes_control_rounding_in_both_grammars() {
    let mut canvas = Canvas::new();
    let key = canvas.visit("https://silhouette.example");
    let member = canvas.graph().get_node(key).unwrap().id;
    for grammar in [false, true] {
        canvas.set_graph_grammar(grammar);
        for shape in [
            Silhouette::Square,
            Silhouette::RoundedSquare,
            Silhouette::Circle,
            Silhouette::Diamond,
            Silhouette::Hexagon,
        ] {
            let mark = NodeMark {
                body: Body::Silhouette(shape),
                ..NodeMark::new(sceno::Representation::Glyph, [Extent::Measured])
            };
            canvas
                .set_node_rule_presentation(
                    canvas.graph_view_epoch(),
                    HashMap::new(),
                    HashMap::from([(member, mark)]),
                )
                .unwrap();
            canvas.frame(800, 600);
            let body = canvas.node_billboard(key).unwrap();
            let radius = match shape {
                Silhouette::Square | Silhouette::Diamond | Silhouette::Hexagon => 0.0,
                Silhouette::RoundedSquare => 9.0_f32.min(body.local_side * 0.5),
                Silhouette::Circle => body.local_side * 0.5,
            };
            assert_eq!(body.corner_radius, radius, "{grammar} {shape:?}");
            let node = canvas.gnode_of[&key];
            let style = canvas
                .node_document
                .dom()
                .attribute(node, &Namespace::from(""), &LocalName::from("style"))
                .unwrap();
            assert!(
                style.contains(&format!("border-radius: {radius}px;")),
                "{style}"
            );
            let delta = body.local_side * body.zoom * 0.44;
            let corner = body.center + euclid::default::Vector2D::new(delta, delta);
            assert_eq!(
                body.contains_screen(corner),
                shape == Silhouette::Square,
                "{grammar} {shape:?}"
            );
        }
    }
}

#[test]
fn repeated_page_uses_the_presented_marks_bounds_and_occurrence_lifetime() {
    let mut canvas = Canvas::new();
    let key = canvas.visit("https://repeat.example");
    let member = canvas.member_of(key).unwrap();
    canvas.set_physics_paused(true);
    canvas.set_camera(CameraView {
        offset: (300.0, 240.0),
        zoom: 1.0,
    });
    let two = |canvas: &Canvas, names: &[&str]| {
        let mut p = compile_rows(canvas, key, names);
        for (&id, name) in &p.occurrence_by_instance {
            let first = name == "one";
            let item = &mut p.scene.items[id.0 as usize];
            item.transform = sceno::Transform2::translation(if first { 0. } else { 160. }, 0.);
            item.footprint = sceno::Footprint::Rect {
                size: if first {
                    sceno::Size2::new(84., 32.)
                } else {
                    sceno::Size2::new(40., 60.)
                },
            };
            if !first {
                p.node_marks
                    .get_mut(&id)
                    .unwrap()
                    .marks
                    .node
                    .as_mut()
                    .unwrap()
                    .body = Body::Silhouette(Silhouette::Square);
                p.scene.honored_holds.push(sceno::HonoredHold {
                    instance: id,
                    placement: sceno::HeldPlacement {
                        source: p.score.items[id.0 as usize].source.clone(),
                        at: item.transform.translate,
                        hold: sceno::Hold::Pinned,
                    },
                });
            }
        }
        p
    };
    canvas
        .set_compiled_projection(&two(&canvas, &["one", "two"]))
        .unwrap();
    let items = canvas.map_items(member).collect::<Vec<_>>();
    assert_eq!(items.len(), 2);
    canvas.frame(800, 600);
    let stamp = canvas.map_frame().unwrap();
    let described = canvas.describe_items(10);
    assert_eq!(described.total, 2);
    let row = |name: &str| described.items.iter().find(|row| row.name == name).unwrap();
    let one = row("Event one");
    let other = row("Event two");
    assert_ne!(one.key, other.key);
    let center = |[x, y, w, h]: [f32; 4]| (x + w * 0.5, y + h * 0.5);
    let a = center(one.rect);
    let b = center(other.rect);
    assert_eq!(&one.rect[2..], &[84., 32.]);
    assert_eq!(&other.rect[2..], &[40., 60.]);
    let first = canvas.map_item_at(stamp, a).unwrap();
    let second = canvas.map_item_at(stamp, b).unwrap();
    assert_ne!(first, second);
    assert_eq!(canvas.map_item_hold(second), Some(sceno::Hold::Pinned));
    assert_eq!(canvas.map_item_hold(first), Some(sceno::Hold::Seeded));
    assert_eq!(canvas.map_item_at(stamp, (a.0 + 38., a.1 + 12.)), None);
    assert_eq!(
        canvas.map_item_at(stamp, (b.0 + 18., b.1 + 25.)),
        Some(second)
    );
    canvas.pointer_down(PointerButton::Left, b.0, b.1);
    canvas
        .set_compiled_projection(&two(&canvas, &["two", "one"]))
        .unwrap();
    canvas.pointer_up(PointerButton::Left, b.0, b.1);
    canvas.frame(800, 600);
    assert_eq!(canvas.map_item_at(stamp, b), None);
    assert_eq!(
        canvas.map_item_at(canvas.map_frame().unwrap(), b),
        Some(second)
    );
    let focused = canvas
        .describe_items(10)
        .items
        .into_iter()
        .filter(|r| r.focused)
        .map(|r| r.key)
        .collect::<Vec<_>>();
    assert_eq!(focused, [other.key]);
    canvas.pointer_down(PointerButton::Left, a.0, a.1);
    canvas
        .set_compiled_projection(&two(&canvas, &["two"]))
        .unwrap();
    assert!(canvas.drag.is_none());
    assert_eq!(canvas.member_of_described(one.key), None);
    assert_eq!(canvas.member_of_map_item(first), None);
    assert_eq!(canvas.member_of_described(other.key), Some(member));
    assert_eq!(canvas.member_of_map_item(second), Some(member));
}
