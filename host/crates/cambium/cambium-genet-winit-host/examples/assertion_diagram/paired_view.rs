// Copyright 2026 Mark Alan Boykin
// SPDX-License-Identifier: MPL-2.0

use cambium::{GenetCtx, GenetElement, View, button_with, el};
use sceno::Rect;

use super::super::{State, sources};
use super::{chart, wire_selection};

use super::super::partition::WIDTH as PARTITION_WIDTH;

pub const PAIRED_CSS: &str = r#"
.paired-diagram {
    padding: 22px 28px;
}
.paired-diagram h1 {
    margin-bottom: 18px;
}
.paired-diagram h2 {
    margin: 0 0 9px;
    font-size: 16px;
}
.paired-diagram h3 {
    margin: 0 0 8px;
    font-size: 14px;
}
.paired-views,
.paired-details {
    display: flex;
    align-items: flex-start;
    gap: 20px;
}
.paired-chart {
    flex: 1 1 auto;
    min-width: 0;
}
.paired-partition-column,
.share-records {
    flex: 0 0 330px;
}
.paired-diagram .diagram-tools {
    margin-top: 9px;
    height: 36px;
}
.paired-diagram .diagram-tools [role="status"] {
    overflow-wrap: anywhere;
}
.partition-map {
    position: relative;
    border-radius: 8px;
    background: #fff;
    box-shadow: inset 0 0 0 1px #becbd0;
}
.partition-tile {
    position: absolute;
    display: block;
    box-sizing: border-box;
    border: 0;
    border-radius: 5px;
    padding: 0;
    overflow: hidden;
    background: #d7e8eb;
    color: #23444f;
    cursor: pointer;
    font: 600 13px Arial, sans-serif;
    text-align: left;
}
.partition-tile[aria-pressed="true"] {
    background: #175d74;
    color: #fff;
}
.partition-tile:focus-visible,
.share-record:focus-visible {
    outline: 2px solid #175d74;
    outline-offset: 2px;
}
.partition-tile-label {
    position: absolute;
    top: 4px;
    left: 9px;
    pointer-events: none;
    right: 6px;
}
.partition-count {
    display: block;
    font-size: 12px;
    margin-top: 3px;
}
.partition-record-area {
    position: absolute;
    box-sizing: border-box;
    border-radius: 3px;
    background: rgba(255, 255, 255, 0.43);
    pointer-events: none;
}
.share-selection {
    box-sizing: border-box;
    display: flex;
    align-items: center;
    height: 36px;
    margin-top: 9px;
}
.paired-details {
    margin-top: 14px;
}
.passage-reader,
.share-records {
    box-sizing: border-box;
    padding: 14px 15px;
    border: 1px solid #becbd0;
    border-radius: 8px;
    background: #fff;
    min-height: 158px;
}
.passage-reader {
    flex: 1 1 auto;
    min-width: 0;
}
.passage-reader p {
    margin: 0;
    line-height: 1.55;
}
.passage-text {
    white-space: pre-wrap;
}
.passage-text mark {
    background: #f8e5ac;
    color: #382707;
}
.paired-placeholder {
    color: #425c65;
    font-size: 14px;
}
.share-record {
    box-sizing: border-box;
    display: block;
    width: 100%;
    margin: 0 0 5px;
    padding: 6px 9px;
    border: 1px solid #b2c4cb;
    border-radius: 4px;
    background: #f4f8f9;
    color: #23444f;
    cursor: pointer;
    text-align: left;
    font: 14px Arial, sans-serif;
}
.share-record[aria-pressed="true"] {
    border-color: #175d74;
    background: #e2f0f3;
}
.record-id {
    display: block;
    font: 12px Consolas, monospace;
    margin-top: 2px;
}
"#;

fn rect_style(rect: Rect, origin: (f32, f32)) -> String {
    format!(
        "left:{}px;top:{}px;width:{}px;height:{}px;",
        rect.origin.x - origin.0,
        rect.origin.y - origin.1,
        rect.size.w,
        rect.size.h,
    )
}

fn partition(state: &State) -> impl View<State, (), GenetCtx, Element = GenetElement> + use<> {
    let tiles: Vec<_> = state
        .partition
        .iter()
        .map(|group| {
            let id = group.source_id;
            let caption = sources::source(id).map_or(group.title, |source| source.short_title);
            let origin = (group.bounds.origin.x, group.bounds.origin.y);
            let members: Vec<_> = group
                .members
                .iter()
                .map(|member| {
                    el::<_, State, ()>("span", ())
                        .attr("class", "partition-record-area")
                        .attr("aria-hidden", "true")
                        .attr("style", rect_style(member.bounds, origin))
                })
                .collect();
            button_with(
                (
                    members,
                    el(
                        "span",
                        (
                            caption,
                            el(
                                "span",
                                format!("{} of {}", group.members.len(), sources::RECORDS.len()),
                            )
                            .attr("class", "partition-count"),
                        ),
                    )
                    .attr("class", "partition-tile-label"),
                ),
                move |state: &mut State, _| state.open_share(id),
            )
            .attr("class", "partition-tile")
            .attr("type", "button")
            .attr(
                "aria-label",
                format!(
                    "{}, {} of {} passage records",
                    group.title,
                    group.members.len(),
                    sources::RECORDS.len()
                ),
            )
            .attr("aria-pressed", pressed(state.selected_share == Some(id)))
            .attr("data-key", format!("share-{id}"))
            .attr("style", rect_style(group.bounds, (0.0, 0.0)))
        })
        .collect();
    el("div", tiles).attr("class", "partition-map").attr(
        "style",
        format!(
            "width:{PARTITION_WIDTH}px;height:{}px;",
            state.diagram.height
        ),
    )
}

fn pressed(selected: bool) -> &'static str {
    if selected { "true" } else { "false" }
}

fn share_records(state: &State) -> impl View<State, (), GenetCtx, Element = GenetElement> + use<> {
    let selected = state
        .partition
        .iter()
        .find(|group| Some(group.source_id) == state.selected_share);
    let records: Vec<_> = selected
        .into_iter()
        .flat_map(|group| &group.members)
        .map(|member| {
            let id = member.record_id;
            let record = sources::record(id).expect("every partition member has a record");
            button_with(
                (record.label, el("span", id).attr("class", "record-id")),
                move |state: &mut State, _| state.open_record(id),
            )
            .attr("class", "share-record")
            .attr("type", "button")
            .attr("aria-pressed", pressed(state.opened_record == Some(id)))
            .attr("data-key", id)
        })
        .collect();
    let empty = selected.is_none().then(|| {
        el("p", "Select a source tile to see its records.")
            .attr("class", "paired-placeholder")
            .attr("data-key", "share-members-empty")
    });
    el("section", (el("h2", "Share records"), empty, records))
        .attr("class", "share-records")
        .attr("data-key", "share-members")
}

fn passage(state: &State) -> impl View<State, (), GenetCtx, Element = GenetElement> + use<> {
    let resolve = || {
        if let Some(id) = state.opened_record {
            let record = sources::record(id)?;
            let source = sources::source(record.source)?;
            let (before, selection, after) = sources::resolve(record)?;
            let heading = format!("{} · {}", source.short_title, record.label);
            return Some((heading, before, Some(selection), after));
        }
        let id = state.selected.as_deref()?;
        let citation = sources::ASSERTIONS
            .iter()
            .find(|assertion| assertion.id == id && assertion.quoted_record.is_none())?;
        let source = sources::source(citation.target)?;
        Some((source.short_title.to_owned(), source.body, None, ""))
    };
    let content = resolve().map(|(heading, before, selection, after)| {
        (
            el("h3", heading),
            el(
                "p",
                (
                    before.to_owned(),
                    selection.map(|selection| {
                        el("mark", selection).attr("data-key", "passage-highlight")
                    }),
                    after.to_owned(),
                ),
            )
            .attr("class", "passage-text"),
        )
    });
    let empty = content.is_none().then(|| {
        let message = if state.opened_record.is_some() || state.selected.is_some() {
            "The referenced passage is unavailable."
        } else {
            "Select a wire or a share record to read its passage."
        };
        el("p", message).attr("class", "paired-placeholder")
    });
    el("section", (el("h2", "Source passage"), empty, content))
        .attr("class", "passage-reader")
        .attr("data-key", "passage-reader")
}

pub fn paired(state: &State) -> impl View<State, (), GenetCtx, Element = GenetElement> + use<> {
    let share = state
        .partition
        .iter()
        .find(|group| Some(group.source_id) == state.selected_share)
        .map_or_else(
            || "Select a source".to_string(),
            |group| {
                format!(
                    "{} of {} passage records",
                    group.members.len(),
                    sources::RECORDS.len()
                )
            },
        );
    el(
        "main",
        (
            el("h1", "Assertions and shares"),
            el(
                "div",
                (
                    el(
                        "section",
                        (
                            el("h2", "Assertion diagram"),
                            chart(state),
                            wire_selection(state),
                        ),
                    )
                    .attr("class", "paired-chart"),
                    el(
                        "section",
                        (
                            el("h2", "Passage records by source"),
                            partition(state),
                            el("div", share)
                                .attr("class", "share-selection")
                                .attr("role", "status")
                                .attr("data-key", "selected-share"),
                        ),
                    )
                    .attr("class", "paired-partition-column"),
                ),
            )
            .attr("class", "paired-views"),
            el("div", (passage(state), share_records(state))).attr("class", "paired-details"),
        ),
    )
    .attr("class", "diagram-app paired-diagram")
}
