// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The Controls section of the appearance drawer.
//!
//! The drawer is a retained document with no native text inputs, so a
//! field here is drawn the way the address is: a box that shows its text
//! and a caret, with the host routing keys to it while it is focused.

use super::*;
use crate::appearance_controls::{ControlRowView, ControlsView, UNSET_HINT};

const SEARCH_HINT: &str = "Label or id";

fn option(label: &str, action: String, selected: bool, role: &str, extra: &str) -> FrameView {
    let mut class = String::from("pelt-appearance-option");
    if !extra.is_empty() {
        class.push(' ');
        class.push_str(extra);
    }
    if selected {
        class.push_str(" pelt-appearance-option-selected");
    }
    let mut view = el::<_, FrameState, ()>("div", label.to_owned())
        .attr("class", class)
        .attr("role", role)
        .attr("aria-label", label.to_owned())
        .attr(ATTR_CHROME_ACTION, action);
    if role == "radio" || role == "checkbox" {
        view = view.attr("aria-checked", if selected { "true" } else { "false" });
    }
    if role == "button" {
        view = view.attr("aria-expanded", if selected { "true" } else { "false" });
    }
    Box::new(view)
}

fn text_field(label: &str, action: String, text: &str, focused: bool, hint: &str) -> FrameView {
    let shown = if focused {
        format!("{text} |")
    } else if text.is_empty() {
        hint.to_owned()
    } else {
        text.to_owned()
    };
    let empty = !focused && text.is_empty();
    Box::new(
        el::<_, FrameState, ()>("div", shown)
            .attr(
                "class",
                if empty {
                    "pelt-appearance-option pelt-control-field pelt-control-unset"
                } else {
                    "pelt-appearance-option pelt-control-field"
                },
            )
            .attr("role", "textbox")
            .attr("aria-label", label.to_owned())
            .attr("aria-readonly", "false")
            .attr(ATTR_CHROME_ACTION, action),
    )
}

fn row_views(index: usize, row: &ControlRowView) -> [FrameView; 2] {
    [
        Box::new(
            el::<_, FrameState, ()>(
                "div",
                if row.changed {
                    format!("{} (changed)", row.label)
                } else {
                    row.label.clone()
                },
            )
            .attr("class", "pelt-appearance-note"),
        ),
        text_field(
            &row.label,
            format!("controls-row-{index}"),
            &row.text,
            row.focused,
            UNSET_HINT,
        ),
    ]
}

/// The Controls button, and when `controls` is present the section below it.
pub(super) fn controls_rows(controls: Option<&ControlsView>) -> Vec<FrameView> {
    let mut rows = vec![option(
        "Controls",
        "controls".to_owned(),
        controls.is_some(),
        "button",
        "pelt-theme-editor",
    )];
    let Some(controls) = controls else {
        return rows;
    };
    rows.push(Box::new(
        el::<_, FrameState, ()>("div", "Control sheets").attr("class", "pelt-appearance-label"),
    ));
    for (index, (label, selected)) in controls.sheets.iter().enumerate() {
        rows.push(option(
            label,
            format!("controls-sheet-{index}"),
            *selected,
            "radio",
            "pelt-saved-theme",
        ));
    }
    rows.push(Box::new(
        el::<_, FrameState, ()>("div", "Search controls").attr("class", "pelt-appearance-label"),
    ));
    rows.push(text_field(
        "Search controls",
        "controls-search".to_owned(),
        &controls.query,
        controls.search_focused,
        SEARCH_HINT,
    ));
    rows.push(option(
        "Changed only",
        "controls-changed".to_owned(),
        controls.changed_only,
        "checkbox",
        "pelt-saved-theme",
    ));
    for (index, row) in controls.rows.iter().enumerate() {
        rows.extend(row_views(index, row));
    }
    if let Some(note) = &controls.note {
        rows.push(Box::new(
            el::<_, FrameState, ()>("div", note.clone())
                .attr("class", "pelt-appearance-note")
                .attr("role", "status"),
        ));
    }
    rows
}

/// The action a Controls element names, by its data attribute value.
pub(super) fn controls_action(value: &str) -> Option<ChromeAction> {
    let index = |prefix: &str| value.strip_prefix(prefix)?.parse::<usize>().ok();
    match value {
        "controls" => Some(ChromeAction::ToggleControls),
        "controls-search" => Some(ChromeAction::ControlSearch),
        "controls-changed" => Some(ChromeAction::ControlChangedOnly),
        _ => index("controls-sheet-")
            .map(ChromeAction::ControlSheet)
            .or_else(|| index("controls-row-").map(ChromeAction::ControlRow)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::appearance_controls::{ControlsState, ROW_LIMIT};
    use crate::appearance_tokens::TokenOverrideFile;
    use workbench::{ContentSource, DocumentRef, Tile};

    fn chrome(appearance: ChromeAppearance) -> WorkspaceChrome {
        WorkspaceChrome {
            title: "Browser".into(),
            address: "fixture".into(),
            route: "Livery".into(),
            status: "Ready".into(),
            theme: AppearanceTheme::Dark,
            address_focused: false,
            can_go_back: false,
            can_go_forward: false,
            engine_label: "Auto".into(),
            engine_menu_open: false,
            engine_selected: Some(ChromeEngineChoice::Automatic),
            engine_choices: vec![ChromeEngineChoice::Automatic],
            inspector: None,
            appearance: Some(appearance),
            diagnostic: None,
            native_caption_space: (0, 0),
            window_controls: false,
            maximized: false,
        }
    }

    fn surface_with(controls: Option<ControlsView>) -> FrisketSurface {
        let tree = TileTree::single(Tile {
            id: TileId(1),
            title: "Browser".into(),
            content: ContentSource::Document(DocumentRef("fixture".into())),
            accent: None,
        });
        let mut appearance = ChromeAppearance::basic(AppearanceTheme::Dark, true);
        appearance.controls = controls;
        let mut surface = FrisketSurface::new(&tree);
        surface.set_chrome(Some(chrome(appearance)));
        // Tall enough that the whole drawer is in view.
        surface.frame(800, 6000).expect("controls drawer frame");
        surface
    }

    fn text(surface: &FrisketSurface) -> String {
        nodes_in_document(surface.document.dom())
            .into_iter()
            .filter_map(|node| surface.document.dom().text(node).map(str::to_owned))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn hit_action(surface: &FrisketSurface, action: &str) -> Option<FrisketHit> {
        let rect = surface.chrome_rect(action)?;
        surface.hit(rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    }

    #[test]
    fn closed_drawer_offers_only_the_controls_button() {
        let surface = surface_with(None);
        assert_eq!(
            hit_action(&surface, "controls"),
            Some(FrisketHit::ChromeAction(ChromeAction::ToggleControls))
        );
        assert!(surface.chrome_rect("controls-search").is_none());
        assert!(!text(&surface).contains("Search controls"));
    }

    #[test]
    fn open_section_draws_sheets_search_switch_and_rows_that_act() {
        let tokens = TokenOverrideFile::in_memory();
        let mut state = ControlsState::default();
        state.toggle();
        state.select_sheet(1);
        let view = state.view(&tokens).expect("open section");
        let first = view.rows.first().expect("a sheet has rows").label.clone();
        let sheet_two = view.sheets[1].0.clone();
        let surface = surface_with(Some(view));
        let text = text(&surface);
        for expected in ["Controls", "Search controls", "Changed only", &first, &sheet_two] {
            assert!(text.contains(expected), "missing {expected:?} in {text}");
        }
        assert!(text.contains("Follows the theme"));
        for (id, action) in [
            ("controls-sheet-0", ChromeAction::ControlSheet(0)),
            ("controls-search", ChromeAction::ControlSearch),
            ("controls-changed", ChromeAction::ControlChangedOnly),
            ("controls-row-0", ChromeAction::ControlRow(0)),
        ] {
            assert_eq!(
                hit_action(&surface, id),
                Some(FrisketHit::ChromeAction(action)),
                "{id}"
            );
        }
        let dom = surface.document.dom();
        let field = nodes_with_attr(dom, ATTR_CHROME_ACTION)
            .into_iter()
            .find(|node| attr(dom, *node, ATTR_CHROME_ACTION).as_deref() == Some("controls-row-0"))
            .expect("first row field");
        assert_eq!(attr(dom, field, "role").as_deref(), Some("textbox"));
        assert_eq!(attr(dom, field, "aria-label").as_deref(), Some(first.as_str()));
    }

    #[test]
    fn a_focused_field_shows_its_text_and_the_cap_is_a_plain_line() {
        let tokens = TokenOverrideFile::in_memory();
        let mut state = ControlsState::default();
        state.toggle();
        state.focus_row(0, &tokens);
        state.insert("12");
        let mut view = state.view(&tokens).expect("open section");
        assert!(view.rows[0].focused);
        view.note = Some(format!("{ROW_LIMIT} of 113 shown; search to narrow"));
        let surface = surface_with(Some(view));
        let text = text(&surface);
        assert!(text.contains("12 |"), "{text}");
        assert!(text.contains("40 of 113 shown; search to narrow"));
    }

    #[test]
    fn every_controls_action_round_trips_through_its_attribute() {
        assert_eq!(controls_action("controls-row-12"), Some(ChromeAction::ControlRow(12)));
        assert_eq!(controls_action("controls-sheet-3"), Some(ChromeAction::ControlSheet(3)));
        assert_eq!(controls_action("controls-row-x"), None);
        assert_eq!(controls_action("appearance-dark"), None);
    }
}
