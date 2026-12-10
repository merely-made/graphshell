/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Control tokens: one named value for each thing a control paints or
//! measures.
//!
//! Styling has three layers, and a value is taken from the first that sets it:
//!
//! 1. An app or a person sets a control token, `--cambium-<control>-<part>`,
//!    on any ancestor of the control ([`control_token_overrides`]).
//! 2. A host written before control tokens sets the older variable the token
//!    lists under [`ControlToken::legacy`].
//! 3. The theme supplies the token's default: a `--tabard-*` colour, font or
//!    measure. With no theme sheet at all, the literal recorded beside it.
//!
//! [`CONTROL_TOKENS`] is the whole list as data. The control stylesheets name
//! tokens only; the build script refuses a raw colour, a raw length in a
//! sized property, a theme value or a legacy variable inside one, then writes
//! the expanded sheet that [`SHELL_CSS`](crate::SHELL_CSS),
//! [`TITLE_BAR_CSS`](crate::TITLE_BAR_CSS) and
//! [`INSTRUMENT_CSS`](crate::INSTRUMENT_CSS) publish.

include!("control_tokens/model.rs");
include!("control_tokens/table.rs");

/// The token named `name` (without the `--cambium-` prefix).
pub fn control_token(name: &str) -> Option<&'static ControlToken> {
    let name = name.strip_prefix(CONTROL_TOKEN_PREFIX).unwrap_or(name);
    CONTROL_TOKENS.iter().find(|token| token.name == name)
}

/// The tokens of one stylesheet, in stylesheet order.
pub fn control_tokens_of(sheet: ControlSheet) -> impl Iterator<Item = &'static ControlToken> {
    CONTROL_TOKENS.iter().filter(move |token| token.sheet == sheet)
}

/// A rule that sets control tokens for everything under `selector`: the
/// override layer. Names may carry the `--cambium-` prefix or not. A name
/// outside the table, or a value that could end the declaration, is refused,
/// so a stored override cannot inject other rules.
///
/// # Errors
///
/// The first name that is not a control token, or the first value that is
/// not a single CSS value.
pub fn control_token_overrides<'a>(
    selector: &str,
    overrides: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<String, String> {
    let mut declarations = String::new();
    for (name, value) in overrides {
        let token = control_token(name).ok_or_else(|| format!("{name} is not a control token"))?;
        let value = value.trim();
        if value.is_empty() || value.contains([';', '{', '}', '<', '\\']) || value.contains("/*") {
            return Err(format!("{}: {value:?} is not a single CSS value", token.property()));
        }
        declarations.push_str(&format!("  {}: {value};\n", token.property()));
    }
    if declarations.is_empty() {
        return Ok(String::new());
    }
    Ok(format!("{selector} {{\n{declarations}}}\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn token_names_are_unique_and_plain() {
        let mut seen = HashSet::new();
        for token in CONTROL_TOKENS {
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

    #[test]
    fn a_reference_prefers_the_token_then_legacy_then_the_theme() {
        let token = control_token("shell-control-min-height").unwrap();
        assert_eq!(token.property(), "--cambium-shell-control-min-height");
        assert_eq!(
            token.reference(),
            "var(--cambium-shell-control-min-height, var(--shell-control-size, var(--tabard-control-2, 28px)))"
        );
        assert_eq!(control_token("--cambium-shell-popup-background").unwrap().kind, ControlTokenKind::Color);
    }

    #[test]
    fn published_sheets_are_expanded_and_the_sources_pass_the_rule() {
        for (sheet, source, published) in [
            (ControlSheet::Shell, include_str!("shell.css"), crate::SHELL_CSS),
            (ControlSheet::TitleBar, include_str!("title_bar.css"), crate::TITLE_BAR_CSS),
            (ControlSheet::Workspace, include_str!("instrument.css"), crate::INSTRUMENT_CSS),
        ] {
            check_control_stylesheet(source, sheet, CONTROL_TOKENS)
                .unwrap_or_else(|errors| panic!("{}: {errors:#?}", sheet.file()));
            assert_eq!(expand_control_tokens(source, CONTROL_TOKENS).unwrap(), published);
            for token in control_tokens_of(sheet) {
                assert!(published.contains(&token.reference()), "{} is unused", token.name);
            }
        }
    }

    #[test]
    fn the_rule_refuses_what_it_names() {
        let tokens = CONTROL_TOKENS;
        for (css, needle) in [
            (".x { color:#17232b; }", "raw colour"),
            (".x { background:rgba(1, 2, 3, .5); }", "raw colour"),
            (".x { padding:3px 6px; }", "raw length"),
            (".x { font-size:var(--tabard-font-label-size); }", "theme value"),
            (".x { color:var(--shell-foreground); }", "legacy variable"),
            (".x { gap:var(--cambium-not-a-token); }", "not in the control token table"),
            (".x { --cambium-shell-popup-radius:2px; }", "never sets a control token"),
            ("@media (pointer: coarse) { .x { min-height:44px; } }", "raw length"),
        ] {
            let errors = check_control_stylesheet(css, ControlSheet::Shell, tokens).unwrap_err();
            assert!(errors.iter().any(|error| error.contains(needle)), "{css}: {errors:#?}");
        }
        // Drawn marks keep their geometry, and a legacy alias may be declared.
        let allowed = ".shell-mark-read .shell-icon-part-0 { border-radius:2px; width:8px; } .x { --workspace-ink: var(--tabard-color-text); padding:0; margin:4px; }";
        let errors = check_control_stylesheet(allowed, ControlSheet::Shell, &[]);
        assert_eq!(errors, Ok(()));
        assert!(expand_control_tokens(".x { gap:var(--cambium-shell-toolbar-gap, 2px); }", tokens).is_err());
    }

    #[test]
    fn overrides_name_table_tokens_and_hold_one_value() {
        let css = control_token_overrides(
            ":root",
            [("shell-popup-radius", "0"), ("--cambium-title-bar-min-height", " 44px ")],
        )
        .unwrap();
        assert_eq!(
            css,
            ":root {\n  --cambium-shell-popup-radius: 0;\n  --cambium-title-bar-min-height: 44px;\n}\n"
        );
        assert_eq!(control_token_overrides(":root", []), Ok(String::new()));
        assert!(control_token_overrides(":root", [("shell-nope", "1px")]).is_err());
        assert!(control_token_overrides(":root", [("shell-popup-radius", "0; color:red")]).is_err());
        assert!(control_token_overrides(":root", [("shell-popup-radius", "0 } body { x")]).is_err());
    }

    #[test]
    fn every_measure_step_a_default_names_exists() {
        // Mirrors Tabard's scale sizes; Cambium does not depend on Tabard.
        for token in CONTROL_TOKENS {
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
