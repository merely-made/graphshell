// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Seed-palette derivation — a few seed colours to the full [`ThemeTokenSet`].
//!
//! A theme is authored as a [`tinct::Seeds`] set (a primary/secondary/
//! tertiary brand triad + a neutral surface hue + a light/dark mode); this
//! module derives Mere's full token set from it. The base palette (surface
//! ladder, text hierarchy, contrast-picked `on_*`) comes from
//! [`tinct::derive_palette`]; the long-tail (chrome surface tiers, radial
//! menu, graph-node chrome) is refined from that base via the OKLCH
//! primitives. Role intent (from the shared Merely theme doc):
//!
//! - **primary** — brand anchor: accent, primary actions, focus.
//! - **secondary** — sympathetic support hue (badge/nav tints).
//! - **tertiary** — "you are here": selection, hover markers, attention.
//!
//! The four built-ins are re-expressed as seeds here ([`builtin_token_sets`]),
//! so the derivation engine is the single authoring path and is proven against
//! them. Every derived set clears `validate_theme_tokens` (the contrast-gated
//! pairs use [`ensure_contrast`]).

use crate::theme::data::ThemeData;
use tinct::oklch::Oklch;
use tinct::{ModeProfile, Seeds, Srgb, best_on, contrast, derive_palette_with, mix};

use crate::Theme;
use crate::theme::chrome::ChromeTheme;
use crate::theme::edge_style::{
    EdgeAccessibilityMode, ThemeAccessibilitySupport, ThemeContract, ThemeEdgeTokens,
};
use crate::theme::registry::{
    GraphNodeChromeTheme, Harmony, THEME_ID_DARK, THEME_ID_DEFAULT, THEME_ID_GRAPHSHELL_NIGHT,
    THEME_ID_HIGH_CONTRAST, THEME_ID_LIGHT, THEME_ID_MERELY, ThemeSource, ThemeTokenSet,
};

// =============================================================================
// Colour helpers
// =============================================================================

fn rgb_tuple(s: Srgb) -> (u8, u8, u8) {
    (s.r, s.g, s.b)
}

/// `fg` if it already clears `target` contrast against `bg`, else `fg` stepped
/// in OKLCH lightness away from `bg` until it does (or clamps to the extreme).
/// Keeps the 4 validator-gated text pairs legible on any seed set.
fn ensure_contrast(fg: Srgb, bg: Srgb, target: f64) -> Srgb {
    if contrast(fg, bg) >= target {
        return fg;
    }
    let o = Oklch::from_srgb(fg);
    // Move toward whichever extreme increases contrast against `bg`.
    let up = best_on(bg) == Srgb::rgb(0xF4, 0xF4, 0xF8); // bg is dark -> brighten fg
    for i in 1..=20 {
        let dl = 0.05 * i as f64;
        let cand = if up { o.lighten(dl) } else { o.darken(dl) }.to_srgb();
        if contrast(cand, bg) >= target {
            return cand;
        }
    }
    best_on(bg)
}

// =============================================================================
// Theme profile (the non-colour config a theme carries alongside its seeds)
// =============================================================================

/// Config a theme carries that is not derivable from colour seeds.
pub struct ThemeProfile {
    pub edge_tokens: ThemeEdgeTokens,
    pub font_scale: f32,
    pub stroke_width: f32,
    /// High-contrast mode: force surfaces to the pure extreme + strokes/text to
    /// max contrast, so the derived set clears the 7:1 gate and reads as the
    /// canonical black-surface / white-text high-contrast theme.
    pub high_contrast: bool,
}

fn standard_accessibility() -> ThemeAccessibilitySupport {
    ThemeAccessibilitySupport {
        supports_monochrome: true,
        supports_high_contrast: true,
        default_edge_mode: EdgeAccessibilityMode::ColorAndPattern,
    }
}

fn standard_contract() -> ThemeContract {
    ThemeContract {
        min_family_luminance_delta: 4.0,
        require_non_color_family_distinction: true,
        require_monochrome_preservation: true,
    }
}

// =============================================================================
// Derivation
// =============================================================================

/// Derive a full [`ThemeTokenSet`] from seeds + profile.
pub fn derive_token_set(
    theme_id: &str,
    display_name: &str,
    seeds: &Seeds,
    profile: &ThemeProfile,
) -> ThemeTokenSet {
    // The base palette derives mode-aware (tinct 0.1.1 `derive_palette_with`):
    // hc modes widen the text/surface separation at the SOURCE, so the token
    // tiers below start from hc-correct text/dim/disabled instead of forcing
    // everything locally. The local hc branches that remain are the stricter
    // meerkat choices (surfaces collapse to the pure extreme; disabled text
    // keeps the old stroke treatment).
    let p = derive_palette_with(
        seeds,
        ModeProfile {
            dark: seeds.dark,
            high_contrast: profile.high_contrast,
        },
    );
    let neutral = Oklch::from_srgb(seeds.neutral);
    let hc = profile.high_contrast;
    let dark = seeds.dark;

    // Surface ladder: a perceptual lightness step off the neutral hue. In
    // high-contrast mode every surface collapses to the pure extreme.
    let step = |dl: f64, ll: f64| -> Srgb {
        if hc {
            return neutral.with_l(if dark { 0.0 } else { 1.0 }).to_srgb();
        }
        neutral.with_l(if dark { dl } else { ll }).to_srgb()
    };
    // A stroke / divider tone: a mid-neutral, or pure-contrast in HC.
    let stroke = |dl: f64, ll: f64| -> Srgb {
        if hc {
            return best_on(neutral.with_l(if dark { 0.0 } else { 1.0 }).to_srgb());
        }
        neutral.with_l(if dark { dl } else { ll }).to_srgb()
    };
    // Body / header / dim / disabled text, contrast-forced in HC.
    let surface = p.surface;
    let text = if hc { best_on(step(0.0, 1.0)) } else { p.text };
    let header = if hc { text } else { p.text_header };
    let dim = if hc { text } else { p.text_dim };
    let disabled = if hc {
        stroke(0.0, 1.0)
    } else {
        p.text_disabled
    };

    // Brand triad (used directly; secondary only tints badges, via `p.secondary`).
    let primary = p.primary;
    let tertiary = p.tertiary;

    // A primary-tinted selection surface (active rows, focus fills).
    let active = if hc {
        primary
    } else {
        mix(p.surface, p.primary, 0.40)
    };

    // --- Surface tiers -----------------------------------------------------
    let toolbar_bg = step(0.205, 0.945);
    let panel_bg = step(0.190, 0.965);
    let surface_bg = step(0.225, 0.975);
    let field_bg = step(0.185, 0.985);
    let control_bg = step(0.260, 0.900);
    let menu_bg = step(0.215, 0.935);
    let disabled_bg = step(0.185, 0.915);
    let hover_bg = step(0.300, 0.900);

    // --- Radial menu -------------------------------------------------------
    let hub_fill = step(0.175, 0.975);
    let hub_text = ensure_contrast(text, hub_fill, 4.5);
    let command_disabled_fill = step(0.180, 0.930);
    let disabled_text = ensure_contrast(dim, command_disabled_fill, 4.5);
    let idle_fill = step(0.260, 0.900);

    // --- Hover label (tooltip) --------------------------------------------
    let hover_label_bg = step(0.155, 0.985).with_alpha(235);
    let hover_label_txt = ensure_contrast(text, hover_label_bg, 4.5);
    let notice = ensure_contrast(p.tertiary, hover_label_bg, 4.5);

    // --- Selection highlight (attention; theme-tinted but high-vis) -------
    let sel_bg = Oklch::from_srgb(p.tertiary)
        .with_l(if dark { 0.86 } else { 0.80 })
        .to_srgb();
    let sel_text = best_on(sel_bg);
    let sel_stroke = best_on(sel_text);

    // --- Status ------------------------------------------------------------
    let success = p.success;
    let danger = p.danger;
    let warning = tertiary;

    ThemeTokenSet {
        theme_id: theme_id.to_string(),
        display_name: display_name.to_string(),
        theme_data: ThemeData {
            background_rgb: rgb_tuple(step(0.160, 0.930)),
            accent_rgb: rgb_tuple(p.primary),
            font_scale: profile.font_scale,
            stroke_width: profile.stroke_width,
        },
        accessibility: standard_accessibility(),
        theme_contract: standard_contract(),
        edge_tokens: profile.edge_tokens.clone(),
        command_notice: notice,
        radial_disabled_text: disabled_text,
        radial_hub_fill: hub_fill,
        radial_hub_stroke: stroke(0.420, 0.620),
        radial_hub_text: hub_text,
        radial_domain_active_fill: if hc {
            primary
        } else {
            mix(p.primary, p.surface, 0.30)
        },
        radial_domain_idle_fill: idle_fill,
        radial_command_active_fill: primary,
        radial_command_hover_fill: hover_bg,
        radial_command_disabled_fill: command_disabled_fill,
        radial_command_text: text,
        radial_chrome_text: dim,
        radial_warning_text: warning,
        hover_label_background: hover_label_bg,
        hover_label_stroke: stroke(0.420, 0.620),
        hover_label_text: hover_label_txt,
        graph_node_search_match: success,
        graph_node_search_match_active: Oklch::from_srgb(p.success).lighten(0.10).to_srgb(),
        graph_node_hover: tertiary,
        graph_node_selection: tertiary,
        graph_node_focus_ring: Oklch::from_srgb(p.primary).lighten(0.18).to_srgb(),
        graph_node_hover_ring: stroke(0.560, 0.560).with_alpha(190),
        graph_node_chrome: GraphNodeChromeTheme {
            workspace_badge_background: (if hc {
                step(0.0, 1.0)
            } else {
                mix(p.surface, p.primary, 0.15)
            })
            .with_alpha(224),
            workspace_badge_text: best_on(surface),
            semantic_badge_background: (if hc {
                step(0.0, 1.0)
            } else {
                mix(p.surface, p.secondary, 0.15)
            })
            .with_alpha(224),
            semantic_badge_text: best_on(surface),
            semantic_badge_overflow_background: step(0.140, 0.880).with_alpha(220),
            semantic_badge_orbit_background: step(0.165, 0.940).with_alpha(230),
            pinned_fill: stroke(0.980, 0.300),
            pinned_stroke: stroke(0.360, 0.500),
            clip_ring: Oklch::from_srgb(p.primary).lighten(0.22).to_srgb(),
            default_stroke: stroke(0.420, 0.600),
        },
        chrome: ChromeTheme {
            toolbar_bg,
            control_bg,
            control_text: text,
            field_bg,
            field_text: text,
            panel_bg,
            surface_bg,
            body_text: text,
            strong_text: header,
            muted_text: dim,
            active_bg: active,
            disabled_text: disabled,
            disabled_bg,
            menu_bg,
            error_text: mix(p.danger, p.text, 0.45),
            error_bg: mix(p.danger, p.bg, 0.75),
        },
        status_success: success,
        status_warning: warning,
        status_error: danger,
        status_neutral: dim,
        workbench_panel_background: surface,
        selection_highlight_background: sel_bg,
        selection_highlight_text: sel_text,
        selection_highlight_stroke: sel_stroke,
        semantic_origin_manual: Oklch::from_srgb(p.primary).lighten(0.12).to_srgb(),
        semantic_origin_semantic: success,
        semantic_origin_anchor: tertiary,
    }
}

// =============================================================================
// Built-in themes (re-expressed as seeds). The derivation engine is the single
// authoring path; bring over Woodshed's curated triad values where they map.
// =============================================================================

/// Slate triad (Woodshed's faithful cool-dark) — used for Default + Dark.
fn slate_triad() -> (Srgb, Srgb, Srgb, Srgb, Srgb) {
    (
        Srgb::rgb(0x33, 0x66, 0xC8), // primary
        Srgb::rgb(0x2E, 0x9D, 0xA6), // secondary
        Srgb::rgb(0xE0, 0xA8, 0x46), // tertiary
        Srgb::rgb(0x4F, 0xB3, 0x6E), // success
        Srgb::rgb(0xD5, 0x4E, 0x4E), // danger
    )
}

/// The non-colour profile for a theme, fully determined by its mode: edge
/// tokens + type/stroke scale follow `(dark, high_contrast)`.
fn profile_for(dark: bool, high_contrast: bool) -> ThemeProfile {
    let edge_tokens = if high_contrast {
        ThemeEdgeTokens::high_contrast_theme()
    } else if dark {
        ThemeEdgeTokens::dark_theme()
    } else {
        ThemeEdgeTokens::light_theme()
    };
    let (font_scale, stroke_width) = if high_contrast {
        (1.1, 1.5)
    } else {
        (1.0, 1.0)
    };
    ThemeProfile {
        edge_tokens,
        font_scale,
        stroke_width,
        high_contrast,
    }
}

/// Derive a [`ThemeTokenSet`] from a [`Theme`] — the single path for both
/// built-ins and user themes. The profile is computed from the def's mode.
pub fn derive_from_def(def: &Theme) -> ThemeTokenSet {
    let seeds = harmonized_seeds(def);
    derive_token_set(
        &def.id,
        &def.name,
        &seeds,
        &profile_for(seeds.dark, def.high_contrast),
    )
}

/// Derive a [`ThemeTokenSet`] from a [`Theme`] under an explicit
/// [`Mode`](crate::theme::registry::Mode) — the theme-modes derivation entry point. The
/// mode, not the def's own `seeds.dark` / `high_contrast`, decides the ladder
/// direction + contrast spread, so one theme derives all four canonical modes.
/// `Custom` modes are not derivable here (they are sheet calculators, T5);
/// they fall back to the dark canonical derivation via [`Mode::dark`].
pub fn derive_from_def_for_mode(def: &Theme, mode: &crate::theme::registry::Mode) -> ThemeTokenSet {
    let mut seeds = harmonized_seeds(def);
    seeds.dark = mode.dark();
    let hc = mode.high_contrast();
    derive_token_set(&def.id, &def.name, &seeds, &profile_for(seeds.dark, hc))
}

/// The mode a def encodes as authored — what the pre-modes registry derived.
/// Activating a theme re-seeds the presentation mode from this, so the four
/// legacy built-ins (Default/Dark/Light/High Contrast) keep their meaning.
pub fn default_mode_for_def(def: &Theme) -> crate::theme::registry::Mode {
    crate::theme::registry::Mode::from_flags(def.seeds.dark, def.high_contrast)
}

/// The def's seeds after applying its [`Harmony`] — the *effective* triad (the
/// accents possibly hue-locked to the primary). The derivation and the editor's
/// colour display both read this, so what you see matches what renders.
/// (Seed-palette harmony.)
pub fn harmonized_seeds(def: &Theme) -> Seeds {
    let mut seeds = def.seeds;
    apply_harmony(&mut seeds, def.harmony);
    seeds
}

/// Apply a [`Harmony`] to seeds in place. `Locked` sets the secondary +
/// tertiary **hue** to the primary's hue plus the stored offset (in degrees),
/// keeping each accent's own chroma + lightness, so editing the base rotates the
/// whole triad. `Custom` leaves the accents untouched. (Seed-palette harmony.)
fn apply_harmony(seeds: &mut Seeds, harmony: Harmony) {
    let Harmony::Locked {
        secondary_deg,
        tertiary_deg,
    } = harmony
    else {
        return;
    };
    let base_h = Oklch::from_srgb(seeds.primary).h;
    let rot = |orig: Srgb, deg: f32| {
        Oklch::from_srgb(orig)
            .with_h(base_h + (deg as f64).to_radians())
            .to_srgb()
    };
    seeds.secondary = rot(seeds.secondary, secondary_deg);
    seeds.tertiary = rot(seeds.tertiary, tertiary_deg);
}

/// The Default built-in's derived token set — the registry's fallback when a
/// requested theme id is missing.
pub fn default_token_set() -> ThemeTokenSet {
    derive_from_def(&builtin_defs().swap_remove(0))
}

/// Convenience: every built-in's derived token set (built-ins re-expressed as
/// seeds, then derived). Used by tests + any consumer wanting the resolved sets
/// without the registry.
pub fn builtin_token_sets() -> Vec<ThemeTokenSet> {
    builtin_defs().iter().map(derive_from_def).collect()
}

/// The built-in theme definitions, re-expressed as seeds. Default + Dark
/// share the Slate triad (Dark pulled toward black); Light is the triad shifted
/// for light surfaces; High Contrast is a yellow accent over forced-black
/// surfaces (high-contrast derivation mode). Merely is the brand seed set and
/// Graphshell night the palette Graphshell's stylesheet hard-coded, so one host
/// can prove two seed sets (Merely design system, 2026-10-16).
pub fn builtin_defs() -> Vec<Theme> {
    let (pr, se, te, ok, no) = slate_triad();
    vec![
        Theme {
            id: THEME_ID_DEFAULT.to_string(),
            name: "Default".to_string(),
            source: ThemeSource::BuiltIn,
            seeds: Seeds {
                primary: pr,
                secondary: se,
                tertiary: te,
                neutral: Srgb::rgb(0x10, 0x14, 0x22),
                text_header: None,
                text_body: None,
                success: ok,
                danger: no,
                dark: true,
            },
            high_contrast: false,
            harmony: Harmony::Custom,
            mode_sheets: Default::default(),
            typography: Default::default(),
            categories: Default::default(),
            measures: Default::default(),
        },
        Theme {
            id: THEME_ID_DARK.to_string(),
            name: "Dark".to_string(),
            source: ThemeSource::BuiltIn,
            seeds: Seeds {
                primary: Srgb::rgb(0x6E, 0xAA, 0xFF),
                secondary: se,
                tertiary: te,
                neutral: Srgb::rgb(0x08, 0x09, 0x0D),
                text_header: None,
                text_body: None,
                success: ok,
                danger: no,
                dark: true,
            },
            high_contrast: false,
            harmony: Harmony::Custom,
            mode_sheets: Default::default(),
            typography: Default::default(),
            categories: Default::default(),
            measures: Default::default(),
        },
        Theme {
            id: THEME_ID_LIGHT.to_string(),
            name: "Light".to_string(),
            source: ThemeSource::BuiltIn,
            seeds: Seeds {
                primary: Srgb::rgb(0x2A, 0x55, 0xB4),
                secondary: Srgb::rgb(0x1F, 0x77, 0x7F),
                tertiary: Srgb::rgb(0xA8, 0x6C, 0x14),
                neutral: Srgb::rgb(0xDF, 0xE3, 0xEE),
                text_header: None,
                text_body: None,
                success: Srgb::rgb(0x2F, 0x8A, 0x4F),
                danger: Srgb::rgb(0xB8, 0x33, 0x33),
                dark: false,
            },
            high_contrast: false,
            harmony: Harmony::Custom,
            mode_sheets: Default::default(),
            typography: Default::default(),
            categories: Default::default(),
            measures: Default::default(),
        },
        Theme {
            id: THEME_ID_HIGH_CONTRAST.to_string(),
            name: "High Contrast".to_string(),
            source: ThemeSource::BuiltIn,
            seeds: Seeds {
                primary: Srgb::rgb(0xFF, 0xE6, 0x00),
                secondary: Srgb::rgb(0x00, 0xFF, 0xAA),
                tertiary: Srgb::rgb(0xFF, 0xE6, 0x00),
                neutral: Srgb::rgb(0x00, 0x00, 0x00),
                text_header: None,
                text_body: None,
                success: Srgb::rgb(0x00, 0xFF, 0xAA),
                danger: Srgb::rgb(0xFF, 0x40, 0x40),
                dark: true,
            },
            high_contrast: true,
            harmony: Harmony::Custom,
            mode_sheets: Default::default(),
            typography: Default::default(),
            categories: Default::default(),
            measures: Default::default(),
        },
        Theme {
            id: THEME_ID_MERELY.to_string(),
            name: "Merely".to_string(),
            source: ThemeSource::BuiltIn,
            seeds: Seeds {
                primary: Srgb::rgb(0x6E, 0x17, 0x12),
                secondary: Srgb::rgb(0x29, 0x48, 0x6B),
                tertiary: Srgb::rgb(0xC7, 0x80, 0x2F),
                neutral: Srgb::rgb(0xF0, 0xEB, 0xDD),
                text_header: None,
                text_body: None,
                success: Srgb::rgb(0x4F, 0xB3, 0x6E),
                danger: Srgb::rgb(0xD5, 0x4E, 0x4E),
                dark: false,
            },
            high_contrast: false,
            harmony: Harmony::Custom,
            mode_sheets: Default::default(),
            typography: Default::default(),
            categories: Default::default(),
            measures: Default::default(),
        },
        Theme {
            id: THEME_ID_GRAPHSHELL_NIGHT.to_string(),
            name: "Graphshell night".to_string(),
            source: ThemeSource::BuiltIn,
            seeds: Seeds {
                primary: Srgb::rgb(0xD3, 0x9B, 0x4A),
                secondary: Srgb::rgb(0x8D, 0xB8, 0xA4),
                tertiary: Srgb::rgb(0xF0, 0xC6, 0x74),
                neutral: Srgb::rgb(0x17, 0x24, 0x2C),
                text_header: None,
                text_body: None,
                success: Srgb::rgb(0x4F, 0xB3, 0x6E),
                danger: Srgb::rgb(0xE9, 0x93, 0x87),
                dark: true,
            },
            high_contrast: false,
            harmony: Harmony::Custom,
            mode_sheets: Default::default(),
            typography: Default::default(),
            categories: Default::default(),
            measures: Default::default(),
        },
    ]
}
