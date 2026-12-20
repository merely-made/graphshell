use serde::{Deserialize, Serialize};

use crate::footprint::Footprint;
use crate::geometry::{Rect, Transform2};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceRef {
    pub adapter: String,
    pub id: String,
}

impl SourceRef {
    pub fn new(adapter: impl Into<String>, id: impl Into<String>) -> Self {
        Self {
            adapter: adapter.into(),
            id: id.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SourceIx(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SpaceId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct InstanceId(pub u32);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Backdrop {
    pub source: SourceIx,
    pub space: SpaceId,
    pub transform: Transform2,
    pub footprint: Footprint,
    pub kind: String,
    pub visible: bool,
    pub collidable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Space {
    pub parent: Option<SpaceId>,
    pub transform: Transform2,
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "RepresentationWire")]
pub enum Representation {
    Glyph,
    Card,
    Snapshot,
    LivePane,
    Open { kind: String },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
enum RepresentationWire {
    Glyph,
    Card,
    Sprite,
    Snapshot,
    LivePane,
    Open { kind: String },
}

impl From<RepresentationWire> for Representation {
    fn from(wire: RepresentationWire) -> Self {
        match wire {
            RepresentationWire::Glyph => Self::Glyph,
            RepresentationWire::Card => Self::Card,
            RepresentationWire::Sprite => Self::Open {
                kind: "sprite".into(),
            },
            RepresentationWire::Snapshot => Self::Snapshot,
            RepresentationWire::LivePane => Self::LivePane,
            RepresentationWire::Open { kind } => Self::Open { kind },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectedItem {
    pub source: SourceIx,
    pub space: SpaceId,
    pub transform: Transform2,
    pub footprint: Footprint,
    pub representation: Representation,
    pub layer: i16,
    pub visible: bool,
    pub hit: Option<Footprint>,
    pub channels: Vec<(String, f32)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoutedRelation {
    #[serde(default, skip_serializing_if = "crate::RelationForm::is_stroke")]
    pub form: crate::RelationForm,
    pub from: InstanceId,
    pub to: InstanceId,
    pub space: SpaceId,
    pub points: Vec<crate::geometry::Vec2>,
    pub kind: Option<String>,
    pub weight: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_key: Option<crate::LinkKey>,
    #[serde(default, skip_serializing_if = "unmarked")]
    pub marks: crate::LinkMarks,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength: Option<f32>,
}

fn unmarked(marks: &crate::LinkMarks) -> bool {
    *marks == crate::LinkMarks::default()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Region {
    pub members: Vec<InstanceId>,
    pub space: SpaceId,
    pub contour: Option<Footprint>,
    pub label: Option<String>,
    pub confidence: f32,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<crate::SceneFrame>,
    pub sources: Vec<SourceRef>,
    pub spaces: Vec<Space>,
    #[serde(default)]
    pub backdrops: Vec<Backdrop>,
    pub items: Vec<ProjectedItem>,
    pub relations: Vec<RoutedRelation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relation_constraints: Vec<crate::RelationConstraintReport>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arrangement_order: Vec<InstanceId>,
    pub regions: Vec<Region>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folds: Vec<crate::Fold>,
    pub bounds: Rect,
    pub generation: u64,
    #[serde(default)]
    pub unmet_holds: Vec<crate::HeldPlacement>,
    #[serde(default)]
    pub honored_holds: Vec<crate::HonoredHold>,
}

impl Scene {
    pub const WORLD: SpaceId = SpaceId(0);

    pub fn new() -> Self {
        Self {
            spaces: vec![Space {
                parent: None,
                transform: Transform2::IDENTITY,
                name: Some("world".into()),
            }],
            ..Default::default()
        }
    }

    pub fn intern_source(&mut self, source: SourceRef) -> SourceIx {
        if let Some(i) = self.sources.iter().position(|s| *s == source) {
            return SourceIx(i as u32);
        }
        self.sources.push(source);
        SourceIx((self.sources.len() - 1) as u32)
    }

    pub fn push_space(
        &mut self,
        parent: SpaceId,
        transform: Transform2,
        name: Option<String>,
    ) -> SpaceId {
        self.spaces.push(Space {
            parent: Some(parent),
            transform,
            name,
        });
        SpaceId((self.spaces.len() - 1) as u32)
    }

    pub fn fold_effect(&self) -> crate::FoldEffect {
        crate::FoldEffect::of(
            self.folds
                .iter()
                .enumerate()
                .map(|(index, fold)| (index as u32, fold)),
        )
    }

    pub fn validate_folds(&self) -> Result<(), crate::FoldError> {
        crate::fold::validate_folds(
            self.folds
                .iter()
                .enumerate()
                .map(|(index, fold)| (index as u32, fold)),
            |id| (id.0 as usize) < self.items.len(),
        )
    }

    pub fn to_world(&self, space: SpaceId) -> Option<Transform2> {
        let mut acc = Transform2::IDENTITY;
        let mut current = space;
        for _ in 0..=self.spaces.len() {
            let s = self.spaces.get(current.0 as usize)?;
            acc = s.transform.then(&acc);
            match s.parent {
                Some(p) => current = p,
                None => return Some(acc),
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Vec2;

    #[test]
    fn a_saved_sprite_rung_reads_as_the_open_rung() {
        let sprite = Representation::Open {
            kind: "sprite".into(),
        };
        let old: Representation = serde_json::from_str(r#""Sprite""#).unwrap();
        assert_eq!(old, sprite);
        let json = serde_json::to_string(&sprite).unwrap();
        assert_eq!(json, r#"{"Open":{"kind":"sprite"}}"#);
        assert_eq!(
            serde_json::from_str::<Representation>(&json).unwrap(),
            sprite
        );
        for core in ["Glyph", "Card", "Snapshot", "LivePane"] {
            let quoted = format!("{core:?}");
            let read: Representation = serde_json::from_str(&quoted).unwrap();
            assert_eq!(serde_json::to_string(&read).unwrap(), quoted);
        }
    }

    #[test]
    fn one_source_many_instances() {
        let mut scene = Scene::new();
        let phrase = scene.intern_source(SourceRef::new("hocket.session", "phrase:7"));
        let again = scene.intern_source(SourceRef::new("hocket.session", "phrase:7"));
        assert_eq!(phrase, again, "interning dedups");
        for _ in 0..2 {
            scene.items.push(ProjectedItem {
                source: phrase,
                space: Scene::WORLD,
                transform: Transform2::IDENTITY,
                footprint: Footprint::Point,
                representation: Representation::Glyph,
                layer: 0,
                visible: true,
                hit: None,
                channels: Vec::new(),
            });
        }
        assert_eq!(scene.sources.len(), 1);
        assert_eq!(scene.items.len(), 2, "one source, two instances");
    }

    #[test]
    fn space_chain_resolves_to_world() {
        let mut scene = Scene::new();
        let hull = scene.push_space(Scene::WORLD, Transform2::translation(100.0, 0.0), None);
        let nested = scene.push_space(hull, Transform2::translation(0.0, 50.0), None);
        let t = scene.to_world(nested).unwrap();
        let p = t.apply(Vec2::ZERO);
        assert_eq!((p.x, p.y), (100.0, 50.0));
    }

    #[test]
    fn space_cycle_is_detected() {
        let mut scene = Scene::new();
        let a = scene.push_space(Scene::WORLD, Transform2::IDENTITY, None);
        let b = scene.push_space(a, Transform2::IDENTITY, None);
        scene.spaces[a.0 as usize].parent = Some(b);
        assert_eq!(
            scene.to_world(b),
            None,
            "cycle resolves to None, not a hang"
        );
    }

    #[test]
    fn scene_round_trips_through_serde() {
        let mut scene = Scene::new();
        let src = scene.intern_source(SourceRef::new("mere.graph", "uuid:abc"));
        scene.backdrops.push(Backdrop {
            source: src,
            space: Scene::WORLD,
            transform: Transform2::IDENTITY,
            footprint: Footprint::Rect {
                size: crate::geometry::Size2::new(320.0, 180.0),
            },
            kind: "mere:grid-paper".into(),
            visible: true,
            collidable: false,
        });
        scene.items.push(ProjectedItem {
            source: src,
            space: Scene::WORLD,
            transform: Transform2::translation(3.0, 4.0),
            footprint: Footprint::Rect {
                size: crate::geometry::Size2::new(40.0, 40.0),
            },
            representation: Representation::Card,
            layer: 1,
            visible: true,
            hit: None,
            channels: Vec::new(),
        });
        scene.relations.push(RoutedRelation {
            form: Default::default(),
            from: InstanceId(0),
            to: InstanceId(0),
            space: Scene::WORLD,
            points: vec![Vec2::ZERO, Vec2::new(3.0, 4.0)],
            kind: Some("traversal".into()),
            weight: Some(0.5),
            link_key: None,
            marks: crate::LinkMarks::default(),
            strength: None,
        });
        let json = serde_json::to_string(&scene).unwrap();
        let back: Scene = serde_json::from_str(&json).unwrap();
        assert_eq!(scene, back);
    }

    #[test]
    fn routed_link_key_round_trips_and_older_scenes_default_it() {
        let mut scene = Scene::new();
        scene.relations.push(RoutedRelation {
            form: Default::default(),
            from: InstanceId(0),
            to: InstanceId(1),
            space: Scene::WORLD,
            points: vec![Vec2::ZERO, Vec2::new(1.0, 2.0)],
            kind: Some("supports".into()),
            weight: None,
            link_key: Some(crate::LinkKey::new(
                crate::LinkStratum::Resource,
                "https://example.test/b",
                "https://example.test/a",
            )),
            marks: crate::LinkMarks {
                forward: true,
                reverse: true,
                opposed: true,
            },
            strength: Some(3.0),
        });
        let value = serde_json::to_value(&scene).unwrap();
        let restored: Scene = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(restored.relations[0].link_key, scene.relations[0].link_key);
        assert_eq!(restored.relations[0].marks, scene.relations[0].marks);
        assert_eq!(restored.relations[0].strength, scene.relations[0].strength);

        let mut legacy = value;
        for field in ["link_key", "marks", "strength"] {
            legacy["relations"][0]
                .as_object_mut()
                .unwrap()
                .remove(field);
        }
        let restored_legacy: Scene = serde_json::from_value(legacy).unwrap();
        assert_eq!(restored_legacy.relations[0].link_key, None);
        assert_eq!(
            restored_legacy.relations[0].marks,
            crate::LinkMarks::default()
        );
        assert_eq!(restored_legacy.relations[0].strength, None);
    }

    #[test]
    fn a_scene_without_folds_writes_no_fold_key() {
        let mut scene = Scene::new();
        let src = scene.intern_source(SourceRef::new("mere.graph", "uuid:abc"));
        for x in [0.0, 10.0] {
            scene.items.push(ProjectedItem {
                source: src,
                space: Scene::WORLD,
                transform: Transform2::translation(x, 0.0),
                footprint: Footprint::Point,
                representation: Representation::Glyph,
                layer: 0,
                visible: true,
                hit: None,
                channels: Vec::new(),
            });
        }
        let bare = serde_json::to_string(&scene).unwrap();
        assert!(!bare.contains("folds"), "fold-free wire is unchanged");

        scene.folds.push(crate::Fold {
            members: vec![InstanceId(0), InstanceId(1)],
            stand_in: crate::StandIn::Member(InstanceId(0)),
            rule: Some(crate::FoldRule::Selection),
            boundary: None,
            label: None,
        });
        assert_eq!(scene.validate_folds(), Ok(()));
        assert!(scene.fold_effect().is_hidden(InstanceId(1)));
        let folded = serde_json::to_string(&scene).unwrap();
        assert_eq!(serde_json::from_str::<Scene>(&folded).unwrap(), scene);

        scene.folds[0].members.push(InstanceId(5));
        assert_eq!(
            scene.validate_folds(),
            Err(crate::FoldError::AbsentMember(InstanceId(5)))
        );
    }
}
