// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Clicks and keys for the Controls section of the appearance drawer.
//!
//! The selection and typing state is `ControlsState`; this is the host side
//! that routes input to it and sends a finished edit through
//! `AppearanceSettingsProvider::apply`.

use super::*;
use crate::appearance_controls::{ControlCommit, is_set, value_text};

pub(super) fn is_controls_action(action: ChromeAction) -> bool {
    matches!(
        action,
        ChromeAction::ToggleControls
            | ChromeAction::ControlSheet(_)
            | ChromeAction::ControlSearch
            | ChromeAction::ControlChangedOnly
            | ChromeAction::ControlRow(_)
    )
}

impl WorkspaceApp {
    pub(super) fn apply_controls_action(&mut self, action: ChromeAction) -> bool {
        if !self.chrome_appearance_open {
            return false;
        }
        let changed = match action {
            ChromeAction::ToggleControls => {
                self.chrome_controls.toggle();
                true
            },
            ChromeAction::ControlSheet(index) => self.chrome_controls.select_sheet(index),
            ChromeAction::ControlSearch => {
                self.chrome_controls.focus_search();
                true
            },
            ChromeAction::ControlChangedOnly => {
                self.chrome_controls.toggle_changed_only();
                true
            },
            ChromeAction::ControlRow(index) => self
                .chrome_controls
                .focus_row(index, self.appearance.tokens()),
            _ => false,
        };
        self.set_chrome_ime_allowed(self.chrome_controls.has_focus());
        changed
    }

    /// Leave a Controls field without applying what was typed in a row.
    pub(super) fn blur_controls(&mut self) {
        if self.chrome_controls.has_focus() {
            self.chrome_controls.blur();
            self.set_chrome_ime_allowed(false);
        }
    }

    pub(super) fn handle_controls_key(&mut self, key: &Key, state: ElementState) -> bool {
        if !self.chrome_controls.has_focus() || state != ElementState::Pressed {
            return false;
        }
        match key {
            Key::Named(NamedKey::Enter) => self.commit_controls(),
            Key::Named(NamedKey::Escape) => self.blur_controls(),
            Key::Named(NamedKey::Backspace) => self.chrome_controls.backspace(),
            Key::Character(text)
                if !self.modifiers.control && !self.modifiers.alt && !self.modifiers.meta =>
            {
                self.chrome_controls.insert(text);
            },
            _ => {},
        }
        true
    }

    pub(super) fn handle_controls_ime(&mut self, ime: &winit::event::Ime) -> bool {
        if !self.chrome_controls.has_focus() {
            return false;
        }
        if let winit::event::Ime::Commit(text) = ime {
            self.chrome_controls.insert(text);
        }
        true
    }

    /// Enter in a field: a row's text is applied, or refused and left out.
    fn commit_controls(&mut self) {
        let commit = self.chrome_controls.commit(self.appearance.tokens());
        self.set_chrome_ime_allowed(false);
        match commit {
            ControlCommit::Nothing => {},
            ControlCommit::Rejected(message) => self.chrome_status = ChromeStatus::Error(message),
            ControlCommit::Write {
                reference,
                id,
                label,
                value,
            } => {
                let set = is_set(&value);
                let shown = value_text(&value);
                match self.appearance.apply(&reference, &id, value) {
                    Ok(()) => {
                        // The chrome stylesheet carries the new value now,
                        // not at some later frame.
                        self.refresh_chrome();
                        let kept = if self.appearance.tokens().is_persistent() {
                            "saved"
                        } else {
                            "session only"
                        };
                        self.chrome_status = ChromeStatus::Message(if set {
                            format!("{label}: {shown} ({kept})")
                        } else {
                            format!("{label} follows the theme ({kept})")
                        });
                    },
                    Err(error) => {
                        self.chrome_status =
                            ChromeStatus::Error(format!("Could not save {label}: {error:?}"));
                    },
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FileThemeChoiceStore;
    use crate::appearance_tokens::{TOKEN_STORE_FILE, token_references};

    const TITLE_BAR: &str = "pelt/appearance/tokens/cambium/title-bar";
    const PROPERTY: &str = "--cambium-title-bar-min-height";

    fn make_app(directory: &Path) -> WorkspaceApp {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("pelt desktop has a parent")
            .join("examples/workspace/p6-appearance/index.html")
            .to_string_lossy()
            .into_owned();
        let store_path = directory.join("appearance.json");
        let tree = tree_from_urls(std::slice::from_ref(&fixture));
        #[cfg(target_os = "windows")]
        let registries = workspace_registries(None);
        #[cfg(not(target_os = "windows"))]
        let registries = workspace_registries();
        let workspace = PeltWorkspace::try_routed(
            tree,
            registries,
            |tile| {
                let ContentSource::Document(DocumentRef(address)) = &tile.content else {
                    unreachable!("controls test contains only documents");
                };
                Ok(PeltTileRequest::new(address, (960, 640)))
            },
            || Box::new(WorkspaceClock(Instant::now())),
        )
        .expect("controls test opens its seed document");
        let frisket = FrisketSurface::new(workspace.tree());
        let config = WorkspaceViewerConfig::new(vec![fixture], WindowingMode::Headed)
            .with_size(960, 640)
            .with_appearance_store_at(
                store_path.clone(),
                FileThemeChoiceStore::load(&store_path).unwrap(),
            );
        #[cfg(target_os = "windows")]
        {
            WorkspaceApp::new(config, workspace, frisket, None)
        }
        #[cfg(not(target_os = "windows"))]
        {
            WorkspaceApp::new(config, workspace, frisket)
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let directory =
            std::env::temp_dir().join(format!("pelt-controls-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        directory
    }

    fn type_text(app: &mut WorkspaceApp, text: &str) {
        for character in text.chars() {
            let key = Key::Character(character.to_string().into());
            assert!(app.handle_chrome_key(&key, ElementState::Pressed));
        }
    }

    fn enter(app: &mut WorkspaceApp) {
        assert!(app.handle_chrome_key(&Key::Named(NamedKey::Enter), ElementState::Pressed));
    }

    fn open_title_bar(app: &mut WorkspaceApp) -> usize {
        assert!(app.apply_chrome_action(ChromeAction::ToggleAppearance));
        assert!(app.apply_chrome_action(ChromeAction::ToggleControls));
        let sheet = token_references()
            .iter()
            .position(|(reference, _)| reference.0 == TITLE_BAR)
            .expect("title bar sheet");
        assert!(app.apply_chrome_action(ChromeAction::ControlSheet(sheet)));
        let view = app.chrome_appearance().controls.expect("open section");
        view.rows
            .iter()
            .position(|row| row.label.ends_with("min height"))
            .expect("min height row")
    }

    #[test]
    fn a_row_edit_is_applied_saved_and_reaches_the_chrome_stylesheet() {
        let directory = scratch("edit");
        let mut app = make_app(&directory);
        assert!(app.chrome_appearance().controls.is_none(), "closed until asked for");
        let row = open_title_bar(&mut app);
        assert!(app.apply_chrome_action(ChromeAction::ControlRow(row)));
        type_text(&mut app, "44");
        enter(&mut app);
        assert_eq!(app.appearance.tokens().overrides().get(PROPERTY), Some("44px"));
        assert!(app.appearance.tokens().css().contains("--cambium-title-bar-min-height: 44px"));
        assert_eq!(
            std::fs::read_to_string(directory.join(TOKEN_STORE_FILE)).unwrap(),
            "--cambium-title-bar-min-height: 44px\n"
        );
        assert!(
            matches!(&app.chrome_status, ChromeStatus::Message(text) if text.contains("44px") && text.contains("saved")),
            "{:?}",
            app.chrome_status.label()
        );
        let view = app.chrome_appearance().controls.unwrap();
        assert!(view.rows[row].changed && view.rows[row].text == "44px" && !view.rows[row].focused);
        // Empty text hands the token back to the theme.
        assert!(app.apply_chrome_action(ChromeAction::ControlRow(row)));
        for _ in 0..4 {
            assert!(app.handle_chrome_key(&Key::Named(NamedKey::Backspace), ElementState::Pressed));
        }
        enter(&mut app);
        assert_eq!(app.appearance.tokens().overrides().get(PROPERTY), None);
        assert!(app.appearance.tokens().css().is_empty());
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn text_the_row_does_not_admit_is_refused_and_a_failed_save_shows_in_the_status() {
        let directory = scratch("refuse");
        let mut app = make_app(&directory);
        let row = open_title_bar(&mut app);
        assert!(app.apply_chrome_action(ChromeAction::ControlRow(row)));
        type_text(&mut app, "tall");
        enter(&mut app);
        assert!(matches!(&app.chrome_status, ChromeStatus::Error(text) if text.contains("\"tall\"")));
        assert!(app.appearance.tokens().overrides().is_empty());
        assert!(!directory.join(TOKEN_STORE_FILE).exists());
        // A save that cannot happen keeps the values in effect.
        std::fs::create_dir(directory.join("control-tokens.txt.new")).unwrap();
        assert!(app.apply_chrome_action(ChromeAction::ControlRow(row)));
        type_text(&mut app, "44");
        enter(&mut app);
        assert!(matches!(&app.chrome_status, ChromeStatus::Error(text) if text.contains("Could not save")));
        assert!(app.appearance.tokens().overrides().is_empty());
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn typing_goes_to_the_search_and_other_clicks_leave_the_field() {
        let directory = scratch("search");
        let mut app = make_app(&directory);
        open_title_bar(&mut app);
        assert!(app.apply_chrome_action(ChromeAction::ControlSearch));
        type_text(&mut app, "radius");
        let view = app.chrome_appearance().controls.unwrap();
        assert_eq!(view.query, "radius");
        assert!(view.search_focused);
        assert!(view.rows.iter().all(|row| row.label.to_lowercase().contains("radius")));
        let _ = app.apply_chrome_action(ChromeAction::Reload);
        assert!(!app.chrome_controls.has_focus());
        assert!(!app.handle_chrome_key(&Key::Character("x".into()), ElementState::Pressed));
        let _ = std::fs::remove_dir_all(directory);
    }
}
