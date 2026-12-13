/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Settings rows built from control token tables.
//!
//! A token table is already the list of what a person can change, so the
//! rows are derived from it and nothing is listed twice. One row per token:
//! a colour token gets a colour control, a single length a length control,
//! and anything else (a number, a font stack, a shadow, a padding of several
//! lengths) a text field. An unset row follows the theme.
//!
//! [`ControlTokenOverrides`] holds what was set. The owner keeps it wherever
//! it keeps its settings ([`ControlTokenOverrides::to_text`]) and appends
//! [`ControlTokenOverrides::css`] after its stylesheets.

use std::collections::BTreeMap;

use control_tokens::{ControlSheet, ControlToken, ControlTokenKind};
use mere_surface_api::settings::{
    SettingColor, SettingControl, SettingLength, SettingLengthUnit, SettingMovement,
    SettingMutability, SettingScope, SettingSecurity, SettingSpec, SettingValue, SettingsError,
};

/// Every token row's id starts with this, followed by the token's custom
/// property without its leading dashes: `token.cambium-shell-popup-radius`.
pub const TOKEN_SETTING_PREFIX: &str = "token.";

/// Values set for control tokens, by custom property. A token that is not
/// here is unset and follows the theme.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ControlTokenOverrides(BTreeMap<String, String>);

impl ControlTokenOverrides {
    /// The value set for `property` (`--cambium-shell-popup-radius`).
    pub fn get(&self, property: &str) -> Option<&str> {
        self.0.get(property).map(String::as_str)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Each property and its value, in property order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(property, value)| (property.as_str(), value.as_str()))
    }

    /// Set `property`, or clear it with `None`.
    ///
    /// # Errors
    ///
    /// When `property` is not a custom property or `value` is not a single
    /// CSS value.
    pub fn set(&mut self, property: &str, value: Option<&str>) -> Result<(), String> {
        if !is_custom_property(property) {
            return Err(format!("{property:?} is not a custom property"));
        }
        match value.map(str::trim) {
            None | Some("") => {
                self.0.remove(property);
            },
            Some(value) => {
                if !is_single_value(value) {
                    return Err(format!("{property}: {value:?} is not a single CSS value"));
                }
                self.0.insert(property.to_owned(), value.to_owned());
            },
        }
        Ok(())
    }

    /// One rule that sets every override for everything under `selector`.
    /// Empty when nothing is set, so it can be appended unconditionally.
    pub fn css(&self, selector: &str) -> String {
        if self.0.is_empty() {
            return String::new();
        }
        let mut css = format!("{selector} {{\n");
        for (property, value) in &self.0 {
            css.push_str(&format!("  {property}: {value};\n"));
        }
        css.push_str("}\n");
        css
    }

    /// The stored form: one `property: value` line per override.
    pub fn to_text(&self) -> String {
        self.0.iter().map(|(property, value)| format!("{property}: {value}\n")).collect()
    }

    /// Read the stored form. Tokens of owners that are not loaded are kept,
    /// so a round trip loses nothing. Lines that are not `property: value`
    /// with a single CSS value are returned as the second item, unread.
    pub fn from_text(text: &str) -> (Self, Vec<String>) {
        let mut overrides = Self::default();
        let mut unread = Vec::new();
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let read = line
                .split_once(':')
                .is_some_and(|(property, value)| {
                    !value.trim().is_empty() && overrides.set(property.trim(), Some(value)).is_ok()
                });
            if !read {
                unread.push(line.to_owned());
            }
        }
        (overrides, unread)
    }
}

fn is_custom_property(property: &str) -> bool {
    property.strip_prefix("--").is_some_and(|name| {
        !name.is_empty()
            && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    })
}

fn is_single_value(value: &str) -> bool {
    !value.is_empty() && !value.contains([';', '{', '}', '<', '\\', '\n']) && !value.contains("/*")
}

/// The settings reference for one sheet's rows under `base`:
/// `pelt/appearance/tokens/cambium/shell`.
pub fn token_sheet_reference(base: &str, sheet: &ControlSheet) -> String {
    format!("{base}/tokens/{}/{}", sheet.prefix.trim_matches('-'), sheet.name)
}

/// The row id for `token` of `sheet`.
pub fn token_setting_id(sheet: &ControlSheet, token: &ControlToken) -> String {
    format!("{TOKEN_SETTING_PREFIX}{}", sheet.property(token).trim_start_matches('-'))
}

/// The sheet and token a row id names.
pub fn token_for_setting<'a>(
    sheets: &[&'a ControlSheet],
    setting_id: &str,
) -> Option<(&'a ControlSheet, &'static ControlToken)> {
    let property = format!("--{}", setting_id.strip_prefix(TOKEN_SETTING_PREFIX)?);
    sheets.iter().find_map(|sheet| {
        let name = property.strip_prefix(sheet.prefix)?;
        sheet.tokens.iter().find(|token| token.name == name).map(|token| (*sheet, token))
    })
}

/// The literal a default ends in: `8px` for `var(--tabard-space-4, 8px)`.
fn default_literal(default: &str) -> &str {
    let mut value = default.trim();
    while let Some(inner) = value.strip_prefix("var(").and_then(|rest| rest.strip_suffix(')')) {
        let mut depth = 0_u32;
        let comma = inner.char_indices().find_map(|(at, character)| {
            match character {
                '(' => depth += 1,
                ')' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => return Some(at),
                _ => {},
            }
            None
        });
        match comma {
            Some(at) => value = inner[at + 1..].trim(),
            None => break,
        }
    }
    value
}

fn length_control() -> SettingControl {
    SettingControl::Length {
        min: Some(0.0),
        max: None,
        step: Some(1.0),
        units: SettingLengthUnit::ALL.to_vec(),
    }
}

/// The control a token is edited with and the value it shows. A stored
/// value the typed control could not show (a colour written as `oklch(...)`,
/// say) is shown as text, so the row never claims to be unset when it is not.
fn control_and_value(token: &ControlToken, stored: Option<&str>) -> (SettingControl, SettingValue) {
    let text = || (SettingControl::Text, SettingValue::Text(stored.unwrap_or_default().to_owned()));
    match token.kind {
        ControlTokenKind::Color => match stored {
            None => (SettingControl::Color, SettingValue::Unset),
            Some(stored) => match SettingColor::parse(stored) {
                Some(color) => (SettingControl::Color, SettingValue::Color(color)),
                None => text(),
            },
        },
        ControlTokenKind::Length
            if SettingLength::parse(default_literal(token.default), SettingLengthUnit::Px)
                .is_some() =>
        {
            match stored {
                None => (length_control(), SettingValue::Unset),
                Some(stored) => match SettingLength::parse(stored, SettingLengthUnit::Px) {
                    Some(length) => (length_control(), SettingValue::Length(length)),
                    None => text(),
                },
            }
        },
        _ => text(),
    }
}

fn label(token: &ControlToken) -> String {
    let mut label = token.name.replace('-', " ");
    if let Some(first) = label.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    label
}

/// One row per token of `sheet`, in table order, showing `overrides`.
pub fn token_setting_specs(sheet: &ControlSheet, overrides: &ControlTokenOverrides) -> Vec<SettingSpec> {
    sheet
        .tokens
        .iter()
        .map(|token| {
            let (control, value) = control_and_value(token, overrides.get(&sheet.property(token)));
            SettingSpec {
                id: token_setting_id(sheet, token),
                label: label(token),
                scope: SettingScope::Application,
                movement: SettingMovement::LocalOnly,
                mutability: SettingMutability::Live,
                security: SettingSecurity::Ordinary,
                control,
                value,
            }
        })
        .collect()
}

/// Apply a write to one token row. `None` when `setting_id` is not a token
/// row, so the caller can try its other settings. `Unset` and empty text
/// clear the token.
pub fn apply_token_setting(
    sheets: &[&ControlSheet],
    overrides: &mut ControlTokenOverrides,
    setting_id: &str,
    value: &SettingValue,
) -> Option<Result<(), SettingsError>> {
    if !setting_id.starts_with(TOKEN_SETTING_PREFIX) {
        return None;
    }
    let Some((sheet, token)) = token_for_setting(sheets, setting_id) else {
        return Some(Err(SettingsError::UnknownSetting(setting_id.into())));
    };
    let invalid = |message: String| SettingsError::InvalidValue {
        setting_id: setting_id.into(),
        message,
    };
    let css = match (token.kind, value) {
        (_, SettingValue::Unset) => None,
        (_, SettingValue::Text(text)) if text.trim().is_empty() => None,
        (ControlTokenKind::Color, SettingValue::Color(color)) => Some(color.to_string()),
        (ControlTokenKind::Length, SettingValue::Length(length)) if length.value.is_finite() => {
            Some(length.to_string())
        },
        (ControlTokenKind::Number, SettingValue::Integer(number)) => Some(number.to_string()),
        (ControlTokenKind::Number, SettingValue::Number(number)) if number.is_finite() => {
            Some(number.to_string())
        },
        (ControlTokenKind::Number, SettingValue::Text(text)) => {
            match text.trim().parse::<f64>() {
                Ok(number) if number.is_finite() => Some(text.trim().to_owned()),
                _ => return Some(Err(invalid(format!("{text:?} is not a number")))),
            }
        },
        (_, SettingValue::Text(text)) => Some(text.trim().to_owned()),
        (kind, other) => {
            return Some(Err(invalid(format!("a {kind:?} token does not take {other:?}"))));
        },
    };
    Some(overrides.set(&sheet.property(token), css.as_deref()).map_err(invalid))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control_sheets::{CONTROL_SHEETS, SHELL, TITLE_BAR};

    fn spec<'a>(specs: &'a [SettingSpec], id: &str) -> &'a SettingSpec {
        specs.iter().find(|spec| spec.id == id).unwrap_or_else(|| panic!("no row {id}"))
    }

    #[test]
    fn every_token_has_one_row_and_its_id_finds_it_again() {
        let overrides = ControlTokenOverrides::default();
        let mut seen = std::collections::HashSet::new();
        for sheet in CONTROL_SHEETS {
            let specs = token_setting_specs(sheet, &overrides);
            assert_eq!(specs.len(), sheet.tokens.len());
            for (spec, token) in specs.iter().zip(sheet.tokens) {
                assert!(seen.insert(spec.id.clone()), "{} twice", spec.id);
                let (found_sheet, found) = token_for_setting(CONTROL_SHEETS, &spec.id).unwrap();
                assert_eq!((found_sheet.name, found.name), (sheet.name, token.name));
                assert!(spec.control.admits(&spec.value), "{}: {:?}", spec.id, spec.value);
            }
        }
        assert_eq!(token_sheet_reference("pelt/appearance", &SHELL), "pelt/appearance/tokens/cambium/shell");
    }

    #[test]
    fn rows_take_the_control_their_token_can_be_edited_with() {
        let overrides = ControlTokenOverrides::default();
        let title = token_setting_specs(&TITLE_BAR, &overrides);
        let height = spec(&title, "token.cambium-title-bar-min-height");
        assert_eq!(height.label, "Title bar min height");
        assert!(matches!(height.control, SettingControl::Length { .. }));
        assert_eq!(height.value, SettingValue::Unset);
        // Two lengths in one value cannot be one length control.
        let padding = spec(&title, "token.cambium-title-bar-caption-padding");
        assert_eq!(padding.control, SettingControl::Text);
        assert_eq!(padding.value, SettingValue::Text(String::new()));
        let hover = spec(&title, "token.cambium-title-bar-caption-hover-background");
        assert_eq!(hover.control, SettingControl::Color);
        assert_eq!(hover.value, SettingValue::Unset);
        assert_eq!(default_literal("var(--a, var(--b, 4px 8px))"), "4px 8px");
        assert_eq!(default_literal("12px"), "12px");
    }

    #[test]
    fn a_write_sets_the_token_and_unset_or_empty_text_clears_it() {
        let mut overrides = ControlTokenOverrides::default();
        let mut apply = |id: &str, value: SettingValue| {
            apply_token_setting(CONTROL_SHEETS, &mut overrides, id, &value)
        };
        apply(
            "token.cambium-title-bar-min-height",
            SettingValue::Length(SettingLength { value: 44.0, unit: SettingLengthUnit::Px }),
        )
        .unwrap()
        .unwrap();
        apply(
            "token.cambium-title-bar-caption-hover-background",
            SettingValue::Color(SettingColor::opaque(0x12, 0x34, 0x56)),
        )
        .unwrap()
        .unwrap();
        apply("token.cambium-title-bar-caption-padding", SettingValue::Text(" 2px 6px ".into()))
            .unwrap()
            .unwrap();
        assert!(apply("chrome.theme", SettingValue::Text("dark".into())).is_none());
        assert!(matches!(
            apply("token.cambium-nope", SettingValue::Unset),
            Some(Err(SettingsError::UnknownSetting(_)))
        ));
        assert!(matches!(
            apply("token.cambium-title-bar-min-height", SettingValue::Boolean(true)),
            Some(Err(SettingsError::InvalidValue { .. }))
        ));
        assert!(matches!(
            apply("token.cambium-title-bar-caption-padding", SettingValue::Text("1px; color: red".into())),
            Some(Err(SettingsError::InvalidValue { .. }))
        ));
        assert_eq!(
            overrides.css(":root"),
            ":root {\n  --cambium-title-bar-caption-hover-background: #123456;\n  \
             --cambium-title-bar-caption-padding: 2px 6px;\n  --cambium-title-bar-min-height: 44px;\n}\n"
        );
        let title = token_setting_specs(&TITLE_BAR, &overrides);
        assert_eq!(
            spec(&title, "token.cambium-title-bar-min-height").value,
            SettingValue::Length(SettingLength { value: 44.0, unit: SettingLengthUnit::Px })
        );
        assert_eq!(
            spec(&title, "token.cambium-title-bar-caption-padding").value,
            SettingValue::Text("2px 6px".into())
        );
        apply_token_setting(
            CONTROL_SHEETS,
            &mut overrides,
            "token.cambium-title-bar-min-height",
            &SettingValue::Unset,
        )
        .unwrap()
        .unwrap();
        apply_token_setting(
            CONTROL_SHEETS,
            &mut overrides,
            "token.cambium-title-bar-caption-padding",
            &SettingValue::Text("  ".into()),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            overrides.css(":root"),
            ":root {\n  --cambium-title-bar-caption-hover-background: #123456;\n}\n"
        );
    }

    #[test]
    fn stored_text_round_trips_and_keeps_what_it_cannot_show_typed() {
        let text = "--cambium-title-bar-caption-hover-background: oklch(0.7 0.1 200)\n\
                    --turnstone-omni-radius: 8px\nnot a line\n--bad: a; b\n";
        let (overrides, unread) = ControlTokenOverrides::from_text(text);
        assert_eq!(unread, vec!["not a line".to_owned(), "--bad: a; b".to_owned()]);
        assert_eq!(overrides.get("--turnstone-omni-radius"), Some("8px"));
        assert_eq!(ControlTokenOverrides::from_text(&overrides.to_text()).0, overrides);
        // A colour the colour control cannot show stays visible as text.
        let title = token_setting_specs(&TITLE_BAR, &overrides);
        let hover = spec(&title, "token.cambium-title-bar-caption-hover-background");
        assert_eq!(hover.control, SettingControl::Text);
        assert_eq!(hover.value, SettingValue::Text("oklch(0.7 0.1 200)".into()));
        assert!(ControlTokenOverrides::default().css(":root").is_empty());
    }
}
