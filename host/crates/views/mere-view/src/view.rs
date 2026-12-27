use std::collections::{BTreeMap, HashMap};

use cambium::{
    AnyView, DetailPopoverEvent, DetailPopoverMode, DetailPopoverState, GenetCtx, GenetElement,
    GraphCanvasNode, GraphCanvasNodeDrag, GraphCanvasRelation, GraphCanvasSubgraph,
    GraphCanvasSwatch, KeyEvent, Keyed, PointerEvent, RelationLine, TextCommand, TextFieldMode,
    TextInput, WheelEvent, button, caret_field_children, el,
    graph_canvas_swatch_with_focus_and_drag_and_relations, on_key, text_command_from_key,
};
use incipit::SessionId;
use sprigging::ColorF;

use crate::layout::{DEFAULT_LAYOUT, SEPARATION, lay_out};
use crate::model::{
    ArchiveEntry, GraphModel, MereNodeKind, MereViewModel, MergeConflictEntry, MergeModel,
    MergeOption, Provenance, SessionEntry, SessionPlacement, SessionStep, StatusNote, TierCard,
};
use crate::tier::{
    ON_SHELF, SAVED_FROM, archive_node_key, archive_of_node, card_listed, card_node_key,
    card_of_node, tier_card, tier_height, tier_shown, tier_widgets,
};

pub type MereViewElement<State, Action> = Box<dyn AnyView<State, Action, GenetCtx, GenetElement>>;

const WIDE_AT: u32 = 560;
const SESSIONS_WIDTH: u32 = 220;
const BAR_HEIGHT: u32 = 40;
const NARROW_BAR_HEIGHT: u32 = 64;
const NARROW_GRAPH_SHARE: f32 = 0.6;
const CONTAINER_WIDTH: u32 = 232;
const OVERMAP_GAP: u32 = 8;
pub(crate) const CONTAINER_PAD: u32 = 8;
pub(crate) const LINE: u32 = 20;
pub(crate) const CONTROL_ROW: u32 = 34;
const OVERMAP_SHARE: f32 = 0.6;

pub const MERE_VIEW_CSS: &str = include_str!(concat!(env!("OUT_DIR"), "/mere_view.css"));

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MereViewRequest {
    Activate(String),
    Mint,
    Session(SessionId, SessionStep),
    Archive(ArchiveRequest),
    Merge(MergeRequest),
    Host(String),
    Layout(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MergeRequest {
    Choose(String, MergeOption),
    Apply,
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ArchiveRequest {
    Save(SessionId),
    Open(String),
    Compose(Vec<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum MereViewEvent {
    #[cfg(feature = "front-canvas")]
    CameraPointer(cambium::PointerPhase, (f32, f32)),
    #[cfg(feature = "front-canvas")]
    CameraZoom((f32, f32), f32),
    #[cfg(feature = "front-canvas")]
    Fit,
    #[cfg(feature = "front-canvas")]
    Inspect { key: String, reveal: bool },

    Hover(Option<String>),
    Focus(Option<String>),
    SelectArchive(String),
    Expand(Option<TierCard>),
    ArchivePopover(String, DetailPopoverEvent),
    MergeDraft {
        key: String,
        seed: String,
        command: TextCommand,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MereViewState {
    pub canvas_only: bool,
    pub folds: Vec<incipit::curation::FoldRecord>,
    pub hovered: Option<String>,
    pub focused: Option<String>,
    pub selected_archives: Vec<String>,
    pub expanded: Option<TierCard>,
    pub archive_popover: Option<(String, DetailPopoverState)>,
    pub focus_return: Option<String>,
    pub merge_drafts: BTreeMap<String, TextInput>,
    #[cfg(feature = "front-canvas")]
    front: front::Front,
    laid: Laid,
    placements: HashMap<String, (f32, f32)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Laid {
    layout: String,
    size: (u32, u32),
    nodes: Vec<String>,
    relations: Vec<(String, String)>,
    positions: HashMap<String, (f32, f32)>,
}

fn wide(width: u32) -> bool {
    width >= WIDE_AT
}

fn body_height(width: u32, height: u32) -> u32 {
    let bar = if wide(width) {
        BAR_HEIGHT
    } else {
        NARROW_BAR_HEIGHT
    };
    height.saturating_sub(bar).max(1)
}

pub(crate) fn has_session_content(model: &MereViewModel) -> bool {
    model.can_mint || !model.sessions.is_empty() || model.archive.is_some()
}

fn overmap_shown(model: &MereViewModel) -> bool {
    model.placement == SessionPlacement::Overmap && !model.hide_graph && has_session_content(model)
}

enum Container<'a> {
    Session(&'a SessionEntry),
    Shelf,
    Mint,
}

fn containers(model: &MereViewModel) -> Vec<Container<'_>> {
    model
        .sessions
        .iter()
        .map(Container::Session)
        .chain(model.archive.is_some().then_some(Container::Shelf))
        .chain(model.can_mint.then_some(Container::Mint))
        .collect()
}

pub(crate) fn archives_on<'a>(
    model: &'a MereViewModel,
    session: Option<&SessionEntry>,
) -> Vec<&'a ArchiveEntry> {
    let Some(archive) = &model.archive else {
        return Vec::new();
    };
    archive
        .entries
        .iter()
        .filter(|entry| {
            let held = entry
                .session
                .filter(|id| model.sessions.iter().any(|session| session.id == *id));
            match session {
                Some(session) => held == Some(session.id),
                None => held.is_none(),
            }
        })
        .collect()
}

pub(crate) fn control_rows(count: usize) -> u32 {
    count.div_ceil(2) as u32
}

fn chip_height(model: &MereViewModel, entry: &ArchiveEntry) -> u32 {
    let can_compose = model
        .archive
        .as_ref()
        .is_some_and(|archive| archive.can_compose);
    LINE + if entry.can_open || can_compose {
        CONTROL_ROW
    } else {
        0
    }
}

pub(crate) fn can_save(model: &MereViewModel, session: &SessionEntry) -> bool {
    model
        .archive
        .as_ref()
        .is_some_and(|archive| archive.save_sessions.contains(&session.id))
}

fn container_height(model: &MereViewModel, container: &Container<'_>) -> u32 {
    let chips = |session| -> u32 {
        archives_on(model, session)
            .into_iter()
            .map(|entry| chip_height(model, entry))
            .sum()
    };
    CONTAINER_PAD * 2
        + match container {
            Container::Session(session) => {
                let steps = session.steps.len() + usize::from(can_save(model, session));
                LINE * 2 + control_rows(steps) * CONTROL_ROW + chips(Some(*session))
            },
            Container::Shelf => {
                let compose = model
                    .archive
                    .as_ref()
                    .is_some_and(|archive| archive.can_compose);
                LINE + if compose { CONTROL_ROW } else { 0 } + chips(None)
            },
            Container::Mint => CONTROL_ROW,
        }
}

fn container_width(width: u32) -> u32 {
    CONTAINER_WIDTH
        .min(width.saturating_sub(OVERMAP_GAP * 2))
        .max(1)
}

fn overmap_band(model: &MereViewModel, width: u32, body: u32) -> u32 {
    if !overmap_shown(model) {
        return 0;
    }
    let per_row = (width.saturating_sub(OVERMAP_GAP) / (container_width(width) + OVERMAP_GAP))
        .max(1) as usize;
    let heights: Vec<u32> = containers(model)
        .iter()
        .map(|container| container_height(model, container))
        .collect();
    let rows: u32 = heights
        .chunks(per_row)
        .map(|row| row.iter().copied().max().unwrap_or(0) + OVERMAP_GAP)
        .sum();
    (OVERMAP_GAP + rows).min((body as f32 * OVERMAP_SHARE) as u32)
}

fn graph_area(model: &MereViewModel, width: u32, height: u32, canvas_only: bool) -> (u32, u32) {
    if canvas_only { return (width.max(1), height.max(1)); }
    if tier_shown(model) {
        (width.max(1), body_height(width, height))
    } else if overmap_shown(model) {
        let body = body_height(width, height);
        (
            width.max(1),
            body.saturating_sub(overmap_band(model, width, body)).max(1),
        )
    } else {
        graph_size(width, height, has_session_content(model))
    }
}

fn catalog_area(
    model: &MereViewModel,
    canvas_only: bool,
    open: Option<TierCard>,
    width: u32,
    height: u32,
) -> (u32, u32) {
    let (width, height) = graph_area(model, width, height, canvas_only);
    (
        width,
        height
            .saturating_sub(tier_height(model, open, height))
            .max(1),
    )
}

fn graph_size(width: u32, height: u32, has_sessions: bool) -> (u32, u32) {
    let body = body_height(width, height);
    if wide(width) {
        (
            if has_sessions {
                width.saturating_sub(SESSIONS_WIDTH).max(1)
            } else {
                width.max(1)
            },
            body,
        )
    } else {
        (
            width.max(1),
            if has_sessions {
                ((body as f32 * NARROW_GRAPH_SHARE) as u32).max(1)
            } else {
                body
            },
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MereView<'a> {
    pub model: &'a MereViewModel,
    pub state: &'a MereViewState,
    pub leaf_key: u64,
    pub width: u32,
    pub height: u32,
}

pub(crate) fn request_button<State, Action, Request>(
    label: impl Into<String>,
    request: MereViewRequest,
    on_request: Request,
    attrs: Vec<(&'static str, String)>,
) -> MereViewElement<State, Action>
where
    State: 'static,
    Action: 'static,
    Request: Fn(&mut State, MereViewRequest) + 'static,
{
    let mut control = button(label, move |state: &mut State, _| {
        on_request(state, request.clone())
    });
    for (name, value) in attrs {
        control = control.attr(name, value);
    }
    Box::new(control)
}

fn bar<State, Action, Change, Request>(
    view: &MereView<'_>,
    _change: Change,
    on_request: Request,
) -> MereViewElement<State, Action>
where
    State: 'static,
    Action: 'static,
    Change: Fn(&mut State, MereViewEvent) + Clone + 'static,
    Request: Fn(&mut State, MereViewRequest) + Clone + 'static,
{
    let model = view.model;
    let title = el::<_, State, Action>("h2", model.title.clone()).attr("class", "mere-view-title");

    let mut actions: Vec<MereViewElement<State, Action>> = Vec::new();
    #[cfg(feature = "front-canvas")]
    if !model.hide_graph && !model.hide_fit && !model.graph.nodes.is_empty() {
        actions.push(Box::new(button("Fit graph", move |s: &mut State, _| _change(s, MereViewEvent::Fit))));
    }
    for action in &model.actions {
        actions.push(request_button(
            action.label.clone(),
            MereViewRequest::Host(action.key.clone()),
            on_request.clone(),
            vec![("data-action", action.key.clone())],
        ));
    }
    let actions = el::<_, State, Action>("div", actions)
        .attr("class", "mere-view-actions")
        .attr("role", "group")
        .attr("aria-label", "Actions");

    let current = view.layout();
    let layouts: Vec<MereViewElement<State, Action>> = model
        .layouts
        .iter()
        .map(|(id, label)| {
            request_button(
                label.clone(),
                MereViewRequest::Layout(id.clone()),
                on_request.clone(),
                vec![
                    ("data-layout", id.clone()),
                    ("aria-pressed", (id == current).to_string()),
                ],
            )
        })
        .collect();
    let mut bar: Vec<MereViewElement<State, Action>> = vec![Box::new(title), Box::new(actions)];
    if !layouts.is_empty() {
        bar.push(Box::new(
            el::<_, State, Action>("div", layouts)
                .attr("class", "mere-view-layouts")
                .attr("role", "group")
                .attr("aria-label", "Layout"),
        ));
    }
    Box::new(el::<_, State, Action>("div", bar).attr("class", "mere-view-bar"))
}

#[cfg(feature = "front-canvas")]
#[path = "view/front.rs"]
mod front;
#[path = "view/state_ops.rs"]
mod state_ops;

#[path = "view/methods.rs"]
mod methods;

#[path = "view/sessions.rs"]
mod sessions;

use sessions::{archive_actions, sessions};

pub(crate) use sessions::{compose_button, session_steps, session_words};

#[path = "view/content.rs"]
mod content;

use content::{graph, merge_card, overmap, status_panel};

#[path = "view/build.rs"]
mod build;

pub use build::mere_view;
