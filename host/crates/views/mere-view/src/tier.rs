use cambium::{
    DetailPopoverEvent, DetailPopoverMode, GraphCanvasNode, GraphCanvasRelation, GraphCanvasSwatch,
    GraphLabelPlacement, Key, Keyed, NamedKey, OverlaySurface, Placement, button,
    detail_popover_panel, el, on_key, request_focus,
};
use incipit::SessionId;
use uuid::Uuid;

use crate::model::{ArchiveEntry, MereNodeKind, MereViewModel, SessionEntry, TierCard};
use crate::view::{
    ArchiveRequest, CONTAINER_PAD, LINE, MereView, MereViewElement, MereViewEvent, MereViewRequest,
    archives_on, can_save, compose_button, control_rows, has_session_content, request_button,
    session_steps, session_words,
};

const TIER_HEIGHT: u32 = 112;
const TIER_SHARE: f32 = 0.45;
const OPEN_TIER_SHARE: f32 = 0.7;
const TIER_CONTROLS_WIDTH: u32 = 148;
const CARD_WIDTH: u32 = 232;
const CARD_TOP: u32 = 8;
const CHIP_ROW: u32 = 28;
pub(crate) const CARD_BORDER: u32 = 2;
pub(crate) const CARD_HEAD: u32 = 34;
pub(crate) const BUTTON_HEIGHT: u32 = 30;
pub(crate) const ROW_GAP: u32 = 4;
pub(crate) const PANEL_BORDER: u32 = 1;
const POPOVER_WIDTH: f32 = 232.0;
const CARD_CLEARANCE: u32 = 22;
const ARCHIVE_ROOM: u32 = 24;

pub const DEFAULT_MAX_ARCHIVE_NODES: usize = 3;

fn max_archive_nodes(model: &MereViewModel) -> usize {
    model.max_archive_nodes.unwrap_or(DEFAULT_MAX_ARCHIVE_NODES)
}

pub const SAVED_FROM: &str = "saved-from";
pub const ON_SHELF: &str = "on-shelf";

pub const SESSION_NODE_PREFIX: &str = "mere-session:";
pub const ARCHIVE_NODE_PREFIX: &str = "mere-archive:";
pub const MORE_NODE_PREFIX: &str = "mere-more:";
pub const SHELF_NODE_KEY: &str = "mere-shelf";

pub fn session_node_key(id: SessionId) -> String {
    format!("{SESSION_NODE_PREFIX}{}", id.as_uuid())
}

pub fn archive_node_key(key: &str) -> String {
    format!("{ARCHIVE_NODE_PREFIX}{key}")
}

pub fn more_node_key(card: TierCard) -> String {
    format!("{MORE_NODE_PREFIX}{}", card_token(card))
}

pub fn card_node_key(card: TierCard) -> String {
    match card {
        TierCard::Session(id) => session_node_key(id),
        TierCard::Shelf => SHELF_NODE_KEY.to_string(),
    }
}

fn card_token(card: TierCard) -> String {
    match card {
        TierCard::Session(id) => id.as_uuid().to_string(),
        TierCard::Shelf => "shelf".to_string(),
    }
}

pub(crate) fn card_of_node(key: &str) -> Option<(TierCard, bool)> {
    let session = |id: &str| Uuid::parse_str(id).ok().map(SessionId::from_uuid);
    if key == SHELF_NODE_KEY {
        return Some((TierCard::Shelf, true));
    }
    if let Some(id) = key.strip_prefix(SESSION_NODE_PREFIX) {
        return session(id).map(|id| (TierCard::Session(id), true));
    }
    let more = key.strip_prefix(MORE_NODE_PREFIX)?;
    if more == "shelf" {
        Some((TierCard::Shelf, false))
    } else {
        session(more).map(|id| (TierCard::Session(id), false))
    }
}

pub(crate) fn archive_of_node(key: &str) -> Option<&str> {
    key.strip_prefix(ARCHIVE_NODE_PREFIX)
}

pub(crate) fn tier_shown(model: &MereViewModel) -> bool {
    model.placement == crate::model::SessionPlacement::Tier
        && !model.hide_graph
        && has_session_content(model)
}

pub(crate) fn card_listed(model: &MereViewModel, card: TierCard) -> bool {
    match card {
        TierCard::Session(id) => model.sessions.iter().any(|session| session.id == id),
        TierCard::Shelf => !archives_on(model, None).is_empty(),
    }
}

fn card_archives(model: &MereViewModel, card: TierCard) -> Vec<&ArchiveEntry> {
    match card {
        TierCard::Session(id) => model
            .sessions
            .iter()
            .find(|session| session.id == id)
            .map(|session| archives_on(model, Some(session)))
            .unwrap_or_default(),
        TierCard::Shelf => archives_on(model, None),
    }
}

fn can_compose(model: &MereViewModel) -> bool {
    model
        .archive
        .as_ref()
        .is_some_and(|archive| archive.can_compose)
}

fn resting_height(height: u32) -> u32 {
    TIER_HEIGHT.min((height as f32 * TIER_SHARE) as u32)
}

pub(crate) fn tier_height(model: &MereViewModel, open: Option<TierCard>, height: u32) -> u32 {
    if !tier_shown(model) {
        return 0;
    }
    let rest = resting_height(height);
    match open.filter(|card| card_listed(model, *card)) {
        Some(card) => {
            let needed = CARD_TOP + card_height(model, card) + CARD_CLEARANCE + ARCHIVE_ROOM;
            rest.max(needed.min((height as f32 * OPEN_TIER_SHARE) as u32))
        },
        None => rest,
    }
}

fn chips_top(model: &MereViewModel, card: TierCard) -> u32 {
    CARD_BORDER
        + CONTAINER_PAD
        + CARD_HEAD
        + match card {
            TierCard::Session(id) => model
                .sessions
                .iter()
                .find(|session| session.id == id)
                .map_or(0, |session| {
                    let steps = session.steps.len() + usize::from(can_save(model, session));
                    LINE + controls_height(control_rows(steps) as usize)
                }),
            TierCard::Shelf => {
                if can_compose(model) {
                    controls_height(1)
                } else {
                    0
                }
            },
        }
}

fn controls_height(rows: usize) -> u32 {
    ROW_GAP + rows as u32 * BUTTON_HEIGHT + rows.saturating_sub(1) as u32 * ROW_GAP
}

pub(crate) fn card_height(model: &MereViewModel, card: TierCard) -> u32 {
    chips_top(model, card)
        + card_archives(model, card).len() as u32 * CHIP_ROW
        + CONTAINER_PAD
        + CARD_BORDER
}

fn label_width(text: &str) -> f32 {
    (text.chars().count() as f32 * 5.6 + 2.0).min(160.0)
}

fn session_label(session: &SessionEntry) -> String {
    let mut label = format!("Session {}", session.name);
    if session.attached {
        label.push_str(", shown here");
    }
    if session.trashed {
        label.push_str(", in the trash");
    }
    label
}

fn archive_label(entry: &ArchiveEntry, held: bool) -> String {
    if held {
        entry.name.clone()
    } else {
        format!("{}, in the archive", entry.name)
    }
}

fn unit(point: (f32, f32), size: (f32, f32), inset: f32) -> (f32, f32) {
    let span = |extent: f32| (extent - 2.0 * inset).max(1.0);
    (
        ((point.0 - inset) / span(size.0)).clamp(0.0, 1.0),
        ((point.1 - inset) / span(size.1)).clamp(0.0, 1.0),
    )
}

fn below_tier(laid: (f32, f32), size: (f32, f32), tier: f32, inset: f32) -> (f32, f32) {
    let below = (size.0, (size.1 - tier).max(1.0));
    let span = |extent: f32| (extent - 2.0 * inset).max(0.0);
    let point = (
        inset + laid.0 * span(below.0),
        tier + inset + laid.1 * span(below.1),
    );
    unit(point, size, inset)
}

pub(crate) fn tier_widgets<State, Action, Change, Request>(
    view: &MereView<'_>,
    swatch: &GraphCanvasSwatch<String, MereNodeKind>,
    on_change: Change,
    on_request: Request,
) -> Vec<MereViewElement<State, Action>>
where
    State: 'static,
    Action: 'static,
    Change: Fn(&mut State, MereViewEvent) + Clone + 'static,
    Request: Fn(&mut State, MereViewRequest) + Clone + 'static,
{
    let model = view.model;
    let width = swatch.width;
    let tier = view.tier_height();
    let mut widgets: Vec<MereViewElement<State, Action>> = vec![Box::new(
        el::<_, State, Action>("div", ())
            .attr("class", "mere-view-tier-rule")
            .attr("aria-hidden", "true")
            .attr("style", format!("top:{tier}px;width:{width}px")),
    )];
    let mut controls: Vec<MereViewElement<State, Action>> = Vec::new();
    if model.can_mint {
        controls.push(request_button(
            "New session",
            MereViewRequest::Mint,
            on_request.clone(),
            vec![("data-request", "mint".into())],
        ));
    }
    if can_compose(model) {
        controls.push(compose_button(view, on_request.clone()));
    }
    if !controls.is_empty() {
        let left = width.saturating_sub(TIER_CONTROLS_WIDTH) + CONTAINER_PAD;
        widgets.push(Box::new(
            el::<_, State, Action>("div", controls)
                .attr("class", "mere-view-tier-controls")
                .attr("role", "group")
                .attr("aria-label", "Overmap")
                .attr(
                    "style",
                    format!(
                        "left:{left}px;top:{CONTAINER_PAD}px;width:{}px",
                        TIER_CONTROLS_WIDTH - CONTAINER_PAD * 2
                    ),
                ),
        ));
    }
    if let Some(popover) = archive_popover(view, swatch, on_change, on_request) {
        widgets.push(Box::new(
            el::<_, State, Action>("div", popover).attr("class", "mere-view-popover-layer"),
        ));
    }
    widgets
}

pub(crate) fn tier_card<State, Action, Change, Request>(
    view: &MereView<'_>,
    swatch: &GraphCanvasSwatch<String, MereNodeKind>,
    on_change: Change,
    on_request: Request,
) -> Keyed<String, MereViewElement<State, Action>>
where
    State: 'static,
    Action: 'static,
    Change: Fn(&mut State, MereViewEvent) + Clone + 'static,
    Request: Fn(&mut State, MereViewRequest) + Clone + 'static,
{
    card(view, swatch, on_change, on_request)
        .into_iter()
        .collect()
}

fn popover_trigger(
    view: &MereView<'_>,
    swatch: &GraphCanvasSwatch<String, MereNodeKind>,
    entry: &ArchiveEntry,
) -> Option<((f32, f32, f32, f32), Placement)> {
    let node = archive_node_key(&entry.key);
    if let Some((_, centre)) = swatch
        .projected_positions()
        .into_iter()
        .find(|(id, _)| **id == node)
    {
        let hit = swatch.hit_size;
        return Some((
            (centre.0 - hit / 2.0, centre.1 - hit / 2.0, hit, hit),
            Placement::Below,
        ));
    }
    let open = view.open_card()?;
    let index = card_archives(view.model, open)
        .iter()
        .position(|chip| chip.key == entry.key)?;
    let region = swatch.projected_node_footprint(&card_node_key(open))?;
    let top = region.top + (chips_top(view.model, open) + index as u32 * CHIP_ROW) as f32;
    Some((
        (region.left, top, region.width, CHIP_ROW as f32),
        Placement::RightOf,
    ))
}

fn archive_popover<State, Action, Change, Request>(
    view: &MereView<'_>,
    swatch: &GraphCanvasSwatch<String, MereNodeKind>,
    on_change: Change,
    on_request: Request,
) -> Option<MereViewElement<State, Action>>
where
    State: 'static,
    Action: 'static,
    Change: Fn(&mut State, MereViewEvent) + Clone + 'static,
    Request: Fn(&mut State, MereViewRequest) + Clone + 'static,
{
    let model = view.model;
    let (key, popover) = view.state.archive_popover.as_ref()?;
    let archive = model.archive.as_ref()?;
    let entry = archive.entries.iter().find(|entry| &entry.key == key)?;
    let (trigger, placement) = popover_trigger(view, swatch, entry)?;
    let saved_from = entry
        .session
        .and_then(|id| model.sessions.iter().find(|session| session.id == id))
        .map_or_else(
            || "In the archive".to_string(),
            |session| format!("Saved from {}", session.name),
        );
    let can_compose = archive.can_compose;
    let rows = usize::from(entry.can_open) + 2 * usize::from(can_compose);
    let panel_height = PANEL_BORDER * 2
        + CONTAINER_PAD * 2
        + LINE * 3
        + match popover.mode {
            DetailPopoverMode::Pinned => controls_height(rows),
            _ => 0,
        };
    let surface = OverlaySurface::new(
        trigger,
        (POPOVER_WIDTH, panel_height as f32),
        (0.0, 0.0, swatch.width as f32, swatch.height as f32),
    )
    .with_placement(placement)
    .with_label(entry.name.clone());
    let words = || {
        (
            el::<_, State, Action>("span", entry.name.clone())
                .attr("class", "mere-view-archive-name"),
            el::<_, State, Action>("span", saved_from.clone())
                .attr("class", "mere-view-archive-from"),
            el::<_, State, Action>("span", entry.detail.clone())
                .attr("class", "mere-view-archive-detail"),
        )
    };
    let mut controls: Vec<MereViewElement<State, Action>> = Vec::new();
    if entry.can_open {
        let request = MereViewRequest::Archive(ArchiveRequest::Open(entry.key.clone()));
        let on_request = on_request.clone();
        let close = on_change.clone();
        let opened = entry.key.clone();
        controls.push(Box::new(request_focus(
            button("Open as session", move |state: &mut State, _| {
                on_request(state, request.clone());
                close(
                    state,
                    MereViewEvent::ArchivePopover(
                        opened.clone(),
                        DetailPopoverEvent::Dismiss(cambium::OverlayDismiss::OutsideClick),
                    ),
                )
            })
            .attr("data-step", "open-archive")
            .attr("data-archive", entry.key.clone())
            .attr("aria-label", format!("Open {} as session", entry.name)),
            true,
        )));
    }
    if can_compose {
        let archive_key = entry.key.clone();
        let select = on_change.clone();
        controls.push(Box::new(request_focus(
            button("Select for composition", move |state: &mut State, _| {
                select(state, MereViewEvent::SelectArchive(archive_key.clone()))
            })
            .attr("data-step", "select-archive")
            .attr(
                "aria-label",
                format!("Select {} for composition", entry.name),
            )
            .attr(
                "aria-pressed",
                view.state
                    .selected_archives
                    .contains(&entry.key)
                    .to_string(),
            ),
            !entry.can_open,
        )));
        controls.push(compose_button(view, on_request));
    }
    let content = (
        words(),
        el::<_, State, Action>("div", controls).attr("class", "mere-view-archive-steps"),
    );
    let key = key.clone();
    detail_popover_panel(
        *popover,
        &surface,
        words(),
        content,
        move |state: &mut State, event| {
            on_change(state, MereViewEvent::ArchivePopover(key.clone(), event))
        },
    )
}

#[path = "tier/methods.rs"]
mod methods;

#[path = "tier/rendering.rs"]
mod rendering;

use rendering::card;
