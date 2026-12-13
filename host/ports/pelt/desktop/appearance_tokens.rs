// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The person's own control token values as appearance settings.
//!
//! Each control sheet Pelt loads is one settings reference under
//! `pelt/appearance/tokens/`, with one row per token. What a person sets is
//! kept beside the appearance choice as `control-tokens.txt` and appended to
//! the chrome stylesheet, after the theme, so it wins over the theme and an
//! unset token follows the theme again.

use std::path::{Path, PathBuf};

use cambium::control_sheets::{CONTROL_SHEETS, ControlSheet};
use cambium::control_token_settings::{
    ControlTokenOverrides, apply_token_setting, token_setting_specs, token_sheet_reference,
};
use mere_surface_api::settings::{SettingSpec, SettingValue, SettingsError};
use workbench::SettingsRef;

use crate::appearance::APPEARANCE_REFERENCE;

/// The file name of the stored overrides, beside the appearance choice.
pub const TOKEN_STORE_FILE: &str = "control-tokens.txt";

/// The control sheets whose tokens Pelt offers.
pub fn token_sheets() -> &'static [&'static ControlSheet] {
    CONTROL_SHEETS
}

/// One settings reference per sheet, in sheet order, with the sheet's label.
pub fn token_references() -> Vec<(SettingsRef, &'static str)> {
    token_sheets()
        .iter()
        .map(|sheet| (SettingsRef(token_sheet_reference(APPEARANCE_REFERENCE, sheet)), sheet.label))
        .collect()
}

/// Where the overrides live for an appearance choice stored at `choice`.
pub fn token_store_path(choice: &Path) -> PathBuf {
    choice.with_file_name(TOKEN_STORE_FILE)
}

/// The person's control token values and where they are kept. Without a
/// path they last for this process only.
#[derive(Clone, Debug, Default)]
pub struct TokenOverrideFile {
    path: Option<PathBuf>,
    overrides: ControlTokenOverrides,
}

impl TokenOverrideFile {
    pub fn in_memory() -> Self {
        Self::default()
    }

    /// Read `path`. A missing file is no overrides.
    ///
    /// # Errors
    ///
    /// When the file cannot be read, or holds a line that is not an
    /// override. The file is left as it is, so nothing in it is lost to a
    /// later save.
    pub fn load(path: impl Into<PathBuf>) -> std::io::Result<Self> {
        let path = path.into();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(error) => return Err(error),
        };
        let (overrides, unread) = ControlTokenOverrides::from_text(&text);
        if let Some(line) = unread.first() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("{}: not a control token line: {line}", path.display()),
            ));
        }
        Ok(Self {
            path: Some(path),
            overrides,
        })
    }

    pub fn overrides(&self) -> &ControlTokenOverrides {
        &self.overrides
    }

    pub fn is_persistent(&self) -> bool {
        self.path.is_some()
    }

    /// The rule to append after the chrome stylesheet; empty when nothing
    /// is set.
    pub fn css(&self) -> String {
        self.overrides.css(":root")
    }

    /// The rows for `reference`. `None` when it is not a token reference.
    pub fn describe(&self, reference: &SettingsRef) -> Option<Vec<SettingSpec>> {
        let sheet = token_sheets()
            .iter()
            .find(|sheet| token_sheet_reference(APPEARANCE_REFERENCE, sheet) == reference.0)?;
        Some(token_setting_specs(sheet, &self.overrides))
    }

    /// Apply a write to a token row. `None` when `reference` is not a token
    /// reference. A failed save keeps the values in effect.
    pub fn apply(
        &mut self,
        reference: &SettingsRef,
        setting_id: &str,
        value: &SettingValue,
    ) -> Option<Result<(), SettingsError>> {
        let sheet = token_sheets()
            .iter()
            .find(|sheet| token_sheet_reference(APPEARANCE_REFERENCE, sheet) == reference.0)?;
        let mut next = self.overrides.clone();
        let applied = apply_token_setting(&[*sheet], &mut next, setting_id, value)
            .unwrap_or_else(|| Err(SettingsError::UnknownSetting(setting_id.into())));
        Some(applied.and_then(|()| {
            self.save(&next).map_err(|error| SettingsError::Storage(error.to_string()))?;
            self.overrides = next;
            Ok(())
        }))
    }

    fn save(&self, overrides: &ControlTokenOverrides) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let staged = path.with_extension("txt.new");
        std::fs::write(&staged, overrides.to_text())?;
        std::fs::rename(&staged, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mere_surface_api::settings::{SettingLength, SettingLengthUnit};

    const TITLE_BAR: &str = "pelt/appearance/tokens/cambium/title-bar";
    const MIN_HEIGHT: &str = "token.cambium-title-bar-min-height";

    fn length(value: f64) -> SettingValue {
        SettingValue::Length(SettingLength {
            value,
            unit: SettingLengthUnit::Px,
        })
    }

    fn scratch(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!("pelt-tokens-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        directory
    }

    #[test]
    fn each_sheet_is_a_reference_and_other_references_are_not_ours() {
        let tokens = TokenOverrideFile::in_memory();
        let references = token_references();
        assert_eq!(references.len(), token_sheets().len());
        for ((reference, _), sheet) in references.iter().zip(token_sheets()) {
            assert_eq!(tokens.describe(reference).unwrap().len(), sheet.tokens.len());
        }
        assert!(tokens.describe(&SettingsRef(APPEARANCE_REFERENCE.into())).is_none());
        assert!(!tokens.is_persistent());
        assert!(tokens.css().is_empty());
    }

    #[test]
    fn a_write_is_saved_shown_and_published_and_unset_removes_it() {
        let directory = scratch("write");
        let path = token_store_path(&directory.join("appearance.json"));
        let reference = SettingsRef(TITLE_BAR.into());
        let mut tokens = TokenOverrideFile::load(&path).unwrap();
        assert!(tokens.is_persistent() && tokens.overrides().is_empty());
        tokens.apply(&reference, MIN_HEIGHT, &length(44.0)).unwrap().unwrap();
        assert_eq!(tokens.css(), ":root {\n  --cambium-title-bar-min-height: 44px;\n}\n");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "--cambium-title-bar-min-height: 44px\n");
        let reloaded = TokenOverrideFile::load(&path).unwrap();
        let rows = reloaded.describe(&reference).unwrap();
        assert_eq!(rows.iter().find(|row| row.id == MIN_HEIGHT).unwrap().value, length(44.0));
        // A row of another sheet is not reachable through this reference.
        assert!(matches!(
            tokens.apply(&reference, "token.cambium-shell-popup-radius", &length(2.0)),
            Some(Err(SettingsError::UnknownSetting(_)))
        ));
        assert!(tokens.apply(&SettingsRef("other".into()), MIN_HEIGHT, &length(1.0)).is_none());
        tokens.apply(&reference, MIN_HEIGHT, &SettingValue::Unset).unwrap().unwrap();
        assert!(tokens.css().is_empty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
        let _ = std::fs::remove_dir_all(directory);
    }

    #[test]
    fn a_file_with_a_line_it_cannot_read_is_refused_and_left_alone() {
        let directory = scratch("refuse");
        let path = directory.join(TOKEN_STORE_FILE);
        let bytes = "--cambium-title-bar-min-height: 44px\nsomething else\n";
        std::fs::write(&path, bytes).unwrap();
        let error = TokenOverrideFile::load(&path).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), bytes);
        let _ = std::fs::remove_dir_all(directory);
    }
}
