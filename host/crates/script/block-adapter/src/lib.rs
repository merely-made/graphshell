use sceno::{Footprint, Scene};
use std::collections::BTreeMap;
use vector_sheet::VectorSheet;

mod convert;
#[cfg(feature = "guest")]
mod guest;
pub use graphshell_endpoint::values::block_adapter as wit;
pub use convert::{MAX_VIEW_BYTES, attrs};
#[cfg(feature = "guest")]
pub use guest::{GuestAdapter, GuestEngine};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub index: usize,
    pub label: String,
    pub before: Option<String>,
    pub after: String,
    pub conflict: bool,
    pub use_update: bool,
}

pub const BACKDROP_SCENE: &str = "backdrop-scene";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandKind {
    Choice,
    Write,
    Text,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub label: String,
    pub default: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub id: String,
    pub label: String,
    pub kind: CommandKind,
    pub arg: Option<Field>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ViewMode {
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Example {
    pub title: String,
    pub body: String,
    pub attrs: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Claim {
    pub class: String,
    pub source_key: Option<String>,
    pub source_versions: Vec<u32>,
    pub pattern: Option<Field>,
    pub commands: Vec<Command>,
    pub views: Vec<ViewMode>,
    pub example: Option<Example>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub index: u32,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BlockInput {
    pub class: String,
    pub body: String,
    pub attrs: BTreeMap<String, String>,
    pub revision: String,
    pub selected: Vec<u32>,
    pub pattern: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunResult {
    Attrs(BTreeMap<String, String>),
    Text(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct ViewAsk {
    pub mode: String,
    pub width: f32,
    pub selected: Option<(u32, u32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventRegion {
    pub bar: u32,
    pub event: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GuestView {
    pub scene: Scene,
    pub sheet: VectorSheet,
    pub width: f32,
    pub height: f32,
    pub description: String,
}

impl GuestView {
    pub fn regions(&self) -> Vec<EventRegion> {
        let mut out = Vec::new();
        for region in &self.scene.regions {
            let (Some(label), Some(&member)) = (region.label.as_ref(), region.members.first())
            else {
                continue;
            };
            let Some(item) = self.scene.items.get(member.0 as usize) else {
                continue;
            };
            let Some(source) = self.scene.sources.get(item.source.0 as usize) else {
                continue;
            };
            let Some((bar, event)) = parse_event_id(&source.id) else {
                continue;
            };
            let Footprint::Rect { size } = item.hit.as_ref().unwrap_or(&item.footprint) else {
                continue;
            };
            let c = item.transform.translate;
            out.push(EventRegion {
                bar,
                event,
                x: c.x - size.w / 2.0,
                y: c.y - size.h / 2.0,
                w: size.w,
                h: size.h,
                label: label.clone(),
            });
        }
        out
    }
}

fn parse_event_id(id: &str) -> Option<(u32, u32)> {
    let rest = id.strip_prefix("bar:")?;
    let (bar, event) = rest.split_once("/event:")?;
    Some((bar.parse().ok()?, event.parse().ok()?))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AdapterError {
    Pending,
    Refused(String),
}

impl From<&str> for AdapterError {
    fn from(text: &str) -> Self {
        Self::Refused(text.to_owned())
    }
}

impl From<String> for AdapterError {
    fn from(text: String) -> Self {
        Self::Refused(text)
    }
}

impl std::fmt::Display for AdapterError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pending => f.write_str("Waiting for the block adapter"),
            Self::Refused(text) => f.write_str(text),
        }
    }
}

pub type Answer<T> = Result<T, AdapterError>;

pub trait BlockAdapter {
    fn claim(&self) -> &Claim;
    fn rows(&self, block: &BlockInput) -> Answer<Vec<Row>>;
    fn choices(&self, block: &BlockInput, command: &str) -> Answer<Vec<Change>>;
    fn apply(
        &self,
        block: &BlockInput,
        command: &str,
        changes: &[Change],
    ) -> Answer<BTreeMap<String, String>>;
    fn run(&self, block: &BlockInput, command: &str, arg: &str) -> Answer<RunResult>;
    fn view(&self, block: &BlockInput, ask: &ViewAsk) -> Answer<Option<GuestView>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event_scene(source_id: &str, labelled: bool) -> GuestView {
        use sceno::{
            ProjectedItem, Region, Representation, Size2, SourceIx, SourceRef, Transform2, Vec2,
        };
        let mut scene = Scene::new();
        scene.sources.push(SourceRef::new("woodshed.event", source_id));
        scene.items.push(ProjectedItem {
            source: SourceIx(0),
            space: Scene::WORLD,
            transform: Transform2 { translate: Vec2::new(60.0, 40.0), ..Transform2::IDENTITY },
            footprint: Footprint::Rect { size: Size2::new(20.0, 30.0) },
            representation: Representation::Open { kind: "event".into() },
            layer: 1,
            visible: true,
            hit: None,
            channels: vec![],
        });
        scene.regions.push(Region {
            members: vec![sceno::InstanceId(0)],
            space: Scene::WORLD,
            contour: None,
            label: labelled.then(|| "Bar 2, event 3".to_string()),
            confidence: 1.0,
        });
        GuestView {
            scene,
            sheet: VectorSheet { width: 100.0, height: 80.0, ops: vec![] },
            width: 100.0,
            height: 80.0,
            description: String::new(),
        }
    }

    fn wit_view(view: &GuestView) -> wit::ViewResult {
        use graphshell_endpoint::values::Convert;
        wit::ViewResult {
            scene: view.scene.clone().convert().unwrap(),
            sheet: view.sheet.clone().convert().unwrap(),
            width: view.width,
            height: view.height,
            description: view.description.clone(),
        }
    }

    #[test]
    fn a_view_arrives_as_values_and_a_bad_one_is_refused() {
        let view = event_scene("bar:0/event:0", true);
        assert_eq!(GuestView::try_from(wit_view(&view)), Ok(view.clone()));
        let mut unpaintable = wit_view(&view);
        unpaintable.sheet.height = f32::INFINITY;
        assert!(GuestView::try_from(unpaintable).is_err());
        let mut huge = wit_view(&view);
        huge.description = "x".repeat(MAX_VIEW_BYTES);
        assert!(GuestView::try_from(huge).unwrap_err().contains("the cap is"));
    }

    #[test]
    fn a_view_reads_from_a_web_workers_json() {
        let view = event_scene("bar:0/event:0", true);
        let json = serde_json::to_value(wit_view(&view)).unwrap();
        let item = &json["scene"]["items"][0];
        assert_eq!(item["representation"], serde_json::json!({ "tag": "open", "val": "event" }));
        assert_eq!(item["footprint"]["tag"], "rect");
        let read: wit::ViewResult = serde_json::from_value(json).unwrap();
        assert_eq!(GuestView::try_from(read), Ok(view));
    }

    #[test]
    fn regions_come_from_the_scene() {
        let view = event_scene("bar:1/event:2", true);
        assert_eq!(
            view.regions(),
            vec![EventRegion { bar: 1, event: 2, x: 50.0, y: 25.0, w: 20.0, h: 30.0, label: "Bar 2, event 3".into() }]
        );
        assert!(event_scene("bar:1/event:2", false).regions().is_empty());
        assert!(event_scene("something-else", true).regions().is_empty());
    }
}
