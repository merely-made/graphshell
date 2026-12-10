// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Shared appearance resolution. Hosts retain their own settings, product
//! roles and stylesheet cascade; authored CSS is never interpreted as seed
//! colors by this boundary.

use crate::library::validate_definition;
use crate::theme::choice::ThemeChoice;
use crate::theme::registry::{Mode, ThemeRegistry};
use crate::theme::seed::default_mode_for_def;
use crate::{ModeExportError, ModePalette, Theme};

/// The authoritative presentation for a selected definition and mode.
/// An authored stylesheet must be rendered by the host's existing cascade.
/// It carries no claimed palette for those arbitrary rules.
// Derived is the common case and is read in place; boxing it would add an
// allocation per resolution for no gain.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum ThemePresentation {
    Derived(ModePalette),
    AuthoredStylesheet(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeChoiceDiagnostic {
    MissingTheme {
        requested_id: String,
        resolved_id: String,
    },
    MissingMode {
        requested_mode: Mode,
        resolved_mode: Mode,
    },
}

impl std::fmt::Display for ThemeChoiceDiagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingTheme {
                requested_id,
                resolved_id,
            } => write!(
                f,
                "Theme {requested_id} is unavailable; using {resolved_id}."
            ),
            Self::MissingMode {
                requested_mode,
                resolved_mode,
            } => write!(
                f,
                "Mode {} is unavailable; using {}.",
                requested_mode.label(),
                resolved_mode.label()
            ),
        }
    }
}

/// Resolution is read-only. `requested` remains byte-for-byte equivalent to
/// the caller's choice so missing libraries or modes can recover later.
/// `resolved.theme_mode` is always `Some`, including the authored default.
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedThemeChoice {
    pub requested: ThemeChoice,
    pub resolved: ThemeChoice,
    pub theme: Theme,
    /// The measures in effect: the theme's, with the choice's seeds over them.
    pub measures: crate::Measures,
    pub presentation: ThemePresentation,
    pub diagnostics: Vec<ThemeChoiceDiagnostic>,
}

impl Theme {
    /// Resolve this exact mode without falling back or mutating the definition.
    /// Attached CSS takes authority even for canonical modes. Custom modes
    /// without a sheet remain explicit errors; no calculator is invented.
    pub fn presentation_for_mode(&self, mode: &Mode) -> Result<ThemePresentation, ModeExportError> {
        self.presentation_with_measures(mode, self.measures)
    }

    /// [`Theme::presentation_for_mode`] with `measures` in place of the
    /// theme's own, for a person's choice. An authored stylesheet gets them as
    /// a leading sheet when they differ from regular; its own rules still win.
    pub fn presentation_with_measures(
        &self,
        mode: &Mode,
        measures: crate::Measures,
    ) -> Result<ThemePresentation, ModeExportError> {
        if let Some(rules) = self.mode_sheet(mode) {
            validate_definition(self).map_err(ModeExportError::InvalidTheme)?;
            let mut sheets = Vec::new();
            let fonts = self.typography.css_custom_properties();
            if !fonts.is_empty() {
                sheets.push(fonts);
            }
            if !measures.is_default() {
                sheets.push(measures.css_custom_properties());
            }
            sheets.extend(rules.clone());
            return Ok(ThemePresentation::AuthoredStylesheet(sheets));
        }
        if matches!(mode, Mode::Custom(_)) {
            validate_definition(self).map_err(ModeExportError::InvalidTheme)?;
        }
        self.palette_for_mode(mode)
            .map(|palette| ThemePresentation::Derived(ModePalette { measures, ..palette }))
    }
}

/// Resolve a requested appearance through the existing registry. Missing
/// identities use its existing fallback; missing custom modes use the chosen
/// definition's default, each with a diagnostic. Invalid definitions remain
/// errors instead of silently being replaced. The registry is never activated.
pub fn resolve_theme_choice(
    registry: &ThemeRegistry,
    choice: &ThemeChoice,
) -> Result<ResolvedThemeChoice, ModeExportError> {
    let resolution = registry.resolve_theme(Some(&choice.theme_id));
    let theme = registry
        .theme_def(&resolution.resolved_id)
        .cloned()
        .ok_or_else(|| {
            ModeExportError::InvalidTheme(
                "the registry's fallback definition is unavailable".into(),
            )
        })?;
    let mut diagnostics = Vec::new();
    if !resolution.matched {
        diagnostics.push(ThemeChoiceDiagnostic::MissingTheme {
            requested_id: choice.theme_id.clone(),
            resolved_id: theme.id.clone(),
        });
    }
    let mut mode = choice
        .theme_mode
        .clone()
        .unwrap_or_else(|| default_mode_for_def(&theme));
    if matches!(mode, Mode::Custom(_)) && theme.mode_sheet(&mode).is_none() {
        let default = default_mode_for_def(&theme);
        diagnostics.push(ThemeChoiceDiagnostic::MissingMode {
            requested_mode: mode,
            resolved_mode: default.clone(),
        });
        mode = default;
    }
    let measures = choice.measures.over(theme.measures);
    let presentation = theme.presentation_with_measures(&mode, measures)?;
    Ok(ResolvedThemeChoice {
        requested: choice.clone(),
        resolved: ThemeChoice {
            fonts: choice.fonts.clone(),
            measures: choice.measures,
            ..ThemeChoice::new(theme.id.clone(), Some(mode))
        },
        theme,
        measures,
        presentation,
        diagnostics,
    })
}

/// The palette a presentation stands for in `mode`. An authored stylesheet
/// carries none of its own, so it borrows the built-in `fallback_theme_id`
/// in the same mode (a custom mode borrows its dark form); both hosts defaulted
/// differently before this was one function.
pub fn presentation_palette(
    presentation: &ThemePresentation,
    mode: &Mode,
    fallback_theme_id: &str,
) -> ModePalette {
    match presentation {
        ThemePresentation::Derived(palette) => palette.clone(),
        ThemePresentation::AuthoredStylesheet(_) => {
            let mode = if matches!(mode, Mode::Custom(_)) { Mode::Dark } else { mode.clone() };
            let built_in = resolve_theme_choice(
                &ThemeRegistry::default(),
                &ThemeChoice::new(fallback_theme_id, Some(mode)),
            )
            .expect("built-in fallback resolves");
            match built_in.presentation {
                ThemePresentation::Derived(palette) => palette,
                ThemePresentation::AuthoredStylesheet(_) => {
                    unreachable!("built-in themes author no sheets")
                },
            }
        },
    }
}

/// `presentation` as a stylesheet in `mode`: the palette's custom properties
/// (the fallback's, under authored rules), then `roles` (the host's role
/// rules), then the exact authored rules, which stay authoritative.
pub fn presentation_stylesheet(
    presentation: &ThemePresentation,
    mode: &Mode,
    fallback_theme_id: &str,
    roles: &str,
) -> String {
    let defaults = presentation_palette(presentation, mode, fallback_theme_id).css_custom_properties();
    let authored = match presentation {
        ThemePresentation::Derived(_) => String::new(),
        ThemePresentation::AuthoredStylesheet(rules) => rules.join("\n"),
    };
    format!("{defaults}\n{roles}\n{authored}")
}
