/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Cambium's control stylesheets and their tokens.
//!
//! Every colour, font and size in Cambium's control stylesheets is a control
//! token,
//! `--cambium-<control>-<part>`, listed as data in [`CONTROL_SHEETS`]. The
//! model, the rule and the build step are the `control_tokens` crate's; the
//! build script runs them over these sheets.

use control_tokens::control_tokens;
pub use control_tokens::{ControlSheet, ControlToken, ControlTokenKind};

include!("control_sheets/sheets.rs");

/// The base widgets' stylesheet: settings rows, text fields, lists, choices,
/// sliders, overlays, data grids and the rest. An app appends it to its own
/// sheet; every colour and size in it is a control token.
pub const CONTROLS_CSS: &str = include_str!(concat!(env!("OUT_DIR"), "/controls.css"));

/// The sheet and token named `name`, with or without the `--cambium-` prefix.
pub fn control_token(name: &str) -> Option<(&'static ControlSheet, &'static ControlToken)> {
    CONTROL_SHEETS
        .iter()
        .find_map(|sheet| sheet.token(name).map(|token| (*sheet, token)))
}

/// A rule that sets Cambium control tokens for everything under `selector`:
/// the override layer an app or a person writes.
///
/// # Errors
///
/// The first name that is not a control token, or the first value that is
/// not a single CSS value.
pub fn control_token_overrides<'a>(
    selector: &str,
    overrides: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<String, String> {
    control_tokens::control_token_overrides(CONTROL_SHEETS, selector, overrides)
}

#[cfg(test)]
mod tests {
    use super::*;
    use control_tokens::{check_control_stylesheet, expand_control_tokens};
    use std::collections::HashSet;

    #[test]
    fn token_names_are_unique_across_sheets_and_plain() {
        let mut seen = HashSet::new();
        for sheet in CONTROL_SHEETS {
            assert_eq!(sheet.prefix, CAMBIUM_PREFIX);
            for token in sheet.tokens {
                assert!(seen.insert(token.name), "{} is listed twice", token.name);
                assert!(
                    token.name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'),
                    "{}",
                    token.name
                );
                assert!(!token.default.is_empty(), "{} has no default", token.name);
                for legacy in token.legacy {
                    assert!(
                        LEGACY_PREFIXES.iter().any(|prefix| legacy.starts_with(prefix)),
                        "{}: {legacy} is not a legacy variable",
                        token.name
                    );
                }
            }
        }
        assert_eq!(seen.len(), 401);
    }

    #[test]
    fn published_sheets_are_the_expanded_sources() {
        for (sheet, source, published) in [
            (&SHELL, include_str!("shell.css"), crate::SHELL_CSS),
            (&TITLE_BAR, include_str!("title_bar.css"), crate::TITLE_BAR_CSS),
            (&WORKSPACE, include_str!("instrument.css"), crate::INSTRUMENT_CSS),
        ] {
            check_control_stylesheet(source, sheet)
                .unwrap_or_else(|errors| panic!("{}: {errors:#?}", sheet.file));
            assert_eq!(expand_control_tokens(source, sheet).unwrap(), published);
        }
    }

    #[test]
    fn lookups_and_overrides_span_every_sheet() {
        let (sheet, token) = control_token("--cambium-title-bar-min-height").unwrap();
        assert_eq!(sheet.name, "title-bar");
        assert_eq!(
            sheet.reference(token),
            "var(--cambium-title-bar-min-height, var(--titlebar-min-height, var(--tabard-control-3, 36px)))"
        );
        let css = control_token_overrides(
            ":root",
            [("shell-popup-radius", "0"), ("workspace-button-min-height", "40px")],
        )
        .unwrap();
        assert_eq!(
            css,
            ":root {\n  --cambium-shell-popup-radius: 0;\n  --cambium-workspace-button-min-height: 40px;\n}\n"
        );
        assert!(control_token_overrides(":root", [("shell-nope", "1px")]).is_err());
    }

    #[test]
    fn every_measure_step_a_default_names_exists() {
        // Mirrors Tabard's scale sizes; Cambium does not depend on Tabard.
        for token in CONTROL_SHEETS.iter().flat_map(|sheet| sheet.tokens) {
            for (family, steps) in [("space", 7), ("radius", 4), ("control", 3), ("motion", 2)] {
                let needle = format!("--tabard-{family}-");
                for (at, _) in token.default.match_indices(&needle) {
                    let digits: String = token.default[at + needle.len()..]
                        .chars()
                        .take_while(char::is_ascii_digit)
                        .collect();
                    let step: usize = digits.parse().unwrap_or(0);
                    assert!((1..=steps).contains(&step), "{}: {}", token.name, token.default);
                }
            }
        }
    }
}
