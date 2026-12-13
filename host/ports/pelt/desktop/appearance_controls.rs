// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The Controls section of Pelt's appearance drawer, without a window.
//!
//! One control sheet is selected at a time. A search box and a "Changed
//! only" switch narrow its rows, and at most [`ROW_LIMIT`] rows are shown.
//! A row is edited as text: empty text clears the token so it follows the
//! theme again, and text the row's control does not admit is not applied
//! and leaves the old value in place.

use mere_surface_api::settings::{
    SettingColor, SettingControl, SettingLength, SettingLengthUnit, SettingSpec, SettingValue,
};
use workbench::SettingsRef;

use crate::appearance_tokens::{TokenOverrideFile, token_references};

/// The most rows built at once.
pub const ROW_LIMIT: usize = 40;

/// Shown in an empty field.
pub const UNSET_HINT: &str = "Follows the theme";

/// The text field a person is typing in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlField {
    Search,
    /// A row, by its place in the filtered list.
    Row(usize),
}

/// What Enter in a field asks the host to do.
#[derive(Clone, Debug, PartialEq)]
pub enum ControlCommit {
    Nothing,
    /// Hand this to `AppearanceSettingsProvider::apply`.
    Write {
        reference: SettingsRef,
        id: String,
        label: String,
        value: SettingValue,
    },
    /// The text is not a value the row takes. Nothing is applied.
    Rejected(String),
}

/// One row as the drawer draws it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ControlRowView {
    pub label: String,
    /// The text in the field, without a caret.
    pub text: String,
    pub changed: bool,
    pub focused: bool,
}

/// The whole section as the drawer draws it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ControlsView {
    /// Sheet labels, and whether each is the selected one.
    pub sheets: Vec<(String, bool)>,
    pub query: String,
    pub search_focused: bool,
    pub changed_only: bool,
    pub rows: Vec<ControlRowView>,
    /// A plain line under the rows: the cap, or that nothing matched.
    pub note: Option<String>,
}

/// The selection, search and typing state of the section.
#[derive(Clone, Debug, Default)]
pub struct ControlsState {
    open: bool,
    sheet: usize,
    query: String,
    changed_only: bool,
    focus: Option<ControlField>,
    buffer: String,
}

impl ControlsState {
    #[cfg(test)]
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Open or close the section. Closing drops any half-typed text.
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.focus = None;
    }

    #[cfg(test)]
    pub fn sheet(&self) -> usize {
        self.sheet
    }

    #[cfg(test)]
    pub fn query(&self) -> &str {
        &self.query
    }

    #[cfg(test)]
    pub fn changed_only(&self) -> bool {
        self.changed_only
    }

    pub fn has_focus(&self) -> bool {
        self.focus.is_some()
    }

    /// Select another sheet. The search and "Changed only" stay as they
    /// are; rows are named by place, so a half-typed edit is dropped.
    pub fn select_sheet(&mut self, index: usize) -> bool {
        if index >= token_references().len() {
            return false;
        }
        self.sheet = index;
        self.focus = None;
        true
    }

    pub fn toggle_changed_only(&mut self) {
        self.changed_only = !self.changed_only;
        self.focus = None;
    }

    pub fn focus_search(&mut self) {
        self.buffer = self.query.clone();
        self.focus = Some(ControlField::Search);
    }

    /// Start editing the row at `index` of the filtered list.
    pub fn focus_row(&mut self, index: usize, tokens: &TokenOverrideFile) -> bool {
        let Some(spec) = self.matching(tokens).into_iter().nth(index) else {
            return false;
        };
        self.buffer = value_text(&spec.value);
        self.focus = Some(ControlField::Row(index));
        true
    }

    /// Leave the field. Typed search text stays as the query; text typed
    /// in a row is dropped.
    pub fn blur(&mut self) {
        self.focus = None;
    }

    pub fn insert(&mut self, text: &str) {
        if self.focus.is_none() {
            return;
        }
        self.buffer.push_str(text);
        self.follow_search();
    }

    pub fn backspace(&mut self) {
        if self.focus.is_none() {
            return;
        }
        self.buffer.pop();
        self.follow_search();
    }

    fn follow_search(&mut self) {
        if self.focus == Some(ControlField::Search) {
            self.query = self.buffer.clone();
        }
    }

    /// Finish typing. A row gives back the write to make.
    pub fn commit(&mut self, tokens: &TokenOverrideFile) -> ControlCommit {
        let Some(ControlField::Row(index)) = self.focus.take() else {
            return ControlCommit::Nothing;
        };
        let Some(spec) = self.matching(tokens).into_iter().nth(index) else {
            return ControlCommit::Nothing;
        };
        let Some(value) = read_text(&spec.control, &self.buffer) else {
            return ControlCommit::Rejected(format!(
                "{} not changed: {:?} is not {}",
                spec.label,
                self.buffer.trim(),
                expected(&spec.control)
            ));
        };
        let Some((reference, _)) = token_references().into_iter().nth(self.sheet) else {
            return ControlCommit::Nothing;
        };
        ControlCommit::Write {
            reference,
            id: spec.id,
            label: spec.label,
            value,
        }
    }

    /// The rows of the selected sheet after the search and "Changed only",
    /// all of them.
    pub fn matching(&self, tokens: &TokenOverrideFile) -> Vec<SettingSpec> {
        let Some((reference, _)) = token_references().into_iter().nth(self.sheet) else {
            return Vec::new();
        };
        let rows = tokens.describe(&reference).unwrap_or_default();
        filter_rows(rows, &self.query, self.changed_only)
    }

    /// What the drawer draws; `None` while the section is closed. At most
    /// [`ROW_LIMIT`] rows are built.
    pub fn view(&self, tokens: &TokenOverrideFile) -> Option<ControlsView> {
        if !self.open {
            return None;
        }
        let matching = self.matching(tokens);
        let total = matching.len();
        let rows = matching
            .into_iter()
            .take(ROW_LIMIT)
            .enumerate()
            .map(|(index, spec)| {
                let focused = self.focus == Some(ControlField::Row(index));
                ControlRowView {
                    changed: is_set(&spec.value),
                    text: if focused {
                        self.buffer.clone()
                    } else {
                        value_text(&spec.value)
                    },
                    label: spec.label,
                    focused,
                }
            })
            .collect();
        Some(ControlsView {
            sheets: token_references()
                .into_iter()
                .enumerate()
                .map(|(index, (_, label))| (label.to_owned(), index == self.sheet))
                .collect(),
            query: self.query.clone(),
            search_focused: self.focus == Some(ControlField::Search),
            changed_only: self.changed_only,
            rows,
            note: limit_note(total),
        })
    }
}

/// The line under the rows when they are capped or absent.
pub fn limit_note(total: usize) -> Option<String> {
    match total {
        0 => Some("No controls match.".to_owned()),
        total if total > ROW_LIMIT => Some(format!("{ROW_LIMIT} of {total} shown; search to narrow")),
        _ => None,
    }
}

/// Whether a row holds a value of the person's own.
pub fn is_set(value: &SettingValue) -> bool {
    match value {
        SettingValue::Unset => false,
        SettingValue::Text(text) => !text.trim().is_empty(),
        _ => true,
    }
}

/// The rows whose label or id holds `query` (any case), and, with
/// `changed_only`, only those that have a value of the person's own.
pub fn filter_rows(rows: Vec<SettingSpec>, query: &str, changed_only: bool) -> Vec<SettingSpec> {
    let query = query.trim().to_lowercase();
    rows.into_iter()
        .filter(|row| {
            (!changed_only || is_set(&row.value))
                && (query.is_empty()
                    || row.label.to_lowercase().contains(&query)
                    || row.id.to_lowercase().contains(&query))
        })
        .collect()
}

/// A value as it is typed in a field.
pub fn value_text(value: &SettingValue) -> String {
    match value {
        SettingValue::Color(color) => color.to_string(),
        SettingValue::Length(length) => length.to_string(),
        SettingValue::Text(text) => text.clone(),
        SettingValue::Integer(number) => number.to_string(),
        SettingValue::Number(number) => number.to_string(),
        SettingValue::Boolean(flag) => flag.to_string(),
        SettingValue::Unset => String::new(),
    }
}

fn expected(control: &SettingControl) -> &'static str {
    match control {
        SettingControl::Color => "a colour",
        SettingControl::Length { .. } => "a length",
        _ => "a value",
    }
}

/// Reads a field back. `None` means the text is not a value the control
/// admits, and the row keeps the value it had. Empty text is `Unset`.
fn read_text(control: &SettingControl, text: &str) -> Option<SettingValue> {
    if text.trim().is_empty() {
        return Some(SettingValue::Unset);
    }
    let value = match control {
        SettingControl::Color => SettingValue::Color(SettingColor::parse(text)?),
        SettingControl::Length { units, .. } => {
            let unit = units.first().copied().unwrap_or(SettingLengthUnit::Px);
            SettingValue::Length(SettingLength::parse(text, unit)?)
        },
        SettingControl::Text => SettingValue::Text(text.trim().to_owned()),
        _ => return None,
    };
    control.admits(&value).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TITLE_BAR: &str = "pelt/appearance/tokens/cambium/title-bar";
    const MIN_HEIGHT: &str = "token.cambium-title-bar-min-height";

    fn sheet_index(reference: &str) -> usize {
        token_references()
            .iter()
            .position(|(sheet, _)| sheet.0 == reference)
            .expect("the title bar sheet is offered")
    }

    fn other_sheet(not: usize) -> usize {
        (0..token_references().len())
            .find(|index| *index != not)
            .expect("more than one sheet")
    }

    fn open_on_title_bar() -> ControlsState {
        let mut state = ControlsState::default();
        state.toggle();
        assert!(state.select_sheet(sheet_index(TITLE_BAR)));
        state
    }

    fn write(
        state: &mut ControlsState,
        tokens: &mut TokenOverrideFile,
        id: &str,
        text: &str,
    ) -> ControlCommit {
        let index = state
            .matching(tokens)
            .iter()
            .position(|row| row.id == id)
            .expect("row is listed");
        assert!(state.focus_row(index, tokens));
        for _ in 0..state.buffer.chars().count() {
            state.backspace();
        }
        state.insert(text);
        let commit = state.commit(tokens);
        if let ControlCommit::Write {
            reference,
            id,
            value,
            ..
        } = &commit
        {
            tokens.apply(reference, id, value).unwrap().unwrap();
        }
        commit
    }

    #[test]
    fn the_search_matches_label_or_id_in_any_case() {
        let tokens = TokenOverrideFile::in_memory();
        let mut state = open_on_title_bar();
        let all = state.matching(&tokens);
        assert!(all.len() > 1);
        state.focus_search();
        state.insert("MIN HEIGHT");
        let rows = state.matching(&tokens);
        assert!(!rows.is_empty() && rows.len() < all.len());
        assert!(rows.iter().any(|row| row.id == MIN_HEIGHT));
        assert!(rows.iter().all(|row| row.label.to_lowercase().contains("min height")));
        for _ in 0..10 {
            state.backspace();
        }
        state.insert("TOKEN.CAMBIUM-TITLE-BAR-MIN");
        assert!(state.matching(&tokens).iter().all(|row| row.id.contains("-min")));
        assert_eq!(state.query(), "TOKEN.CAMBIUM-TITLE-BAR-MIN");
    }

    #[test]
    fn changed_only_lists_rows_with_a_value_of_the_person_own() {
        let mut tokens = TokenOverrideFile::in_memory();
        let mut state = open_on_title_bar();
        assert!(state.matching(&tokens).len() > 1);
        write(&mut state, &mut tokens, MIN_HEIGHT, "44");
        state.toggle_changed_only();
        let rows = state.matching(&tokens);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, MIN_HEIGHT);
        let view = state.view(&tokens).unwrap();
        assert_eq!(view.rows.len(), 1);
        assert!(view.rows[0].changed);
        assert_eq!(view.rows[0].text, "44px");
        // Clearing the field hands the token back to the theme.
        write(&mut state, &mut tokens, MIN_HEIGHT, "");
        assert!(state.matching(&tokens).is_empty());
        assert!(tokens.css().is_empty());
        let view = state.view(&tokens).unwrap();
        assert_eq!(view.note.as_deref(), Some("No controls match."));
    }

    #[test]
    fn switching_sheet_keeps_the_search_and_the_switch_but_drops_a_half_typed_edit() {
        let tokens = TokenOverrideFile::in_memory();
        let mut state = open_on_title_bar();
        state.focus_search();
        state.insert("height");
        state.toggle_changed_only();
        assert!(state.focus_row(0, &tokens) || state.matching(&tokens).is_empty());
        state.focus_search();
        let other = other_sheet(state.sheet());
        assert!(state.select_sheet(other));
        assert_eq!(state.sheet(), other);
        assert_eq!(state.query(), "height");
        assert!(state.changed_only());
        assert!(!state.has_focus());
        assert!(!state.select_sheet(token_references().len()), "no such sheet");
        assert_eq!(state.sheet(), other);
        assert!(state.is_open());
    }

    #[test]
    fn an_applied_write_reaches_the_stylesheet_and_empty_text_removes_it() {
        let mut tokens = TokenOverrideFile::in_memory();
        let mut state = open_on_title_bar();
        let commit = write(&mut state, &mut tokens, MIN_HEIGHT, "44");
        assert!(matches!(
            &commit,
            ControlCommit::Write { value: SettingValue::Length(_), .. }
        ));
        assert_eq!(tokens.css(), ":root {\n  --cambium-title-bar-min-height: 44px;\n}\n");
        assert!(!state.has_focus());
        write(&mut state, &mut tokens, MIN_HEIGHT, "  ");
        assert!(tokens.css().is_empty());
    }

    #[test]
    fn text_the_control_does_not_admit_is_not_applied_and_keeps_the_old_value() {
        let mut tokens = TokenOverrideFile::in_memory();
        let mut state = open_on_title_bar();
        write(&mut state, &mut tokens, MIN_HEIGHT, "44");
        let before = tokens.css();
        let commit = write(&mut state, &mut tokens, MIN_HEIGHT, "tall");
        let ControlCommit::Rejected(message) = commit else {
            panic!("expected a refusal, got {commit:?}");
        };
        assert!(message.contains("\"tall\"") && message.contains("a length"), "{message}");
        assert_eq!(tokens.css(), before);
        assert!(!state.has_focus());
        let view = state.view(&tokens).unwrap();
        let row = view.rows.iter().find(|row| row.label.ends_with("min height")).unwrap();
        assert_eq!(row.text, "44px");
    }

    #[test]
    fn rows_are_capped_and_the_cap_is_said() {
        assert_eq!(limit_note(ROW_LIMIT), None);
        assert_eq!(limit_note(113).as_deref(), Some("40 of 113 shown; search to narrow"));
        assert_eq!(limit_note(0).as_deref(), Some("No controls match."));
        let tokens = TokenOverrideFile::in_memory();
        let mut state = ControlsState::default();
        state.toggle();
        for index in 0..token_references().len() {
            state.select_sheet(index);
            let total = state.matching(&tokens).len();
            let view = state.view(&tokens).unwrap();
            assert_eq!(view.rows.len(), total.min(ROW_LIMIT));
            assert_eq!(view.note.is_some(), total > ROW_LIMIT || total == 0);
        }
    }

    #[test]
    fn a_closed_section_has_no_view_and_a_blur_keeps_the_query() {
        let tokens = TokenOverrideFile::in_memory();
        let mut state = ControlsState::default();
        assert!(state.view(&tokens).is_none());
        state.toggle();
        state.focus_search();
        state.insert("bar");
        state.blur();
        assert_eq!(state.query(), "bar");
        assert_eq!(state.commit(&tokens), ControlCommit::Nothing);
        state.toggle();
        assert!(state.view(&tokens).is_none());
    }
}
