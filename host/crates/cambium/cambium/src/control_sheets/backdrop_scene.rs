// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control tokens of `backdrop_scene.css`, in stylesheet order. One line per thing the
// sheet paints or measures: kind, name, legacy variables, then the default.

/// `backdrop_scene.css` and its control tokens.
pub const BACKDROP_SCENE: ControlSheet = ControlSheet {
    name: "backdrop-scene",
    label: "Backdrop scene",
    file: "backdrop_scene.css",
    prefix: CAMBIUM_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        Length "backdrop-scene-bar-gap" [] => "var(--tabard-space-3, 6px)";
        Length "backdrop-scene-bar-padding" [] => "var(--tabard-space-4, 8px) var(--tabard-space-5, 12px)";
        Color "backdrop-scene-bar-border-bottom" ["--workspace-rule"] => "var(--tabard-color-surface-2, #444d3e)";
        Length "backdrop-scene-reading-padding" [] => "var(--tabard-space-5, 12px)";
        Color "backdrop-scene-reading-border-left" ["--workspace-rule"] => "var(--tabard-color-surface-2, #444d3e)";
        Length "backdrop-scene-reading-heading-font-size" [] => "var(--tabard-font-interface-size, 13px)";
        Length "backdrop-scene-reading-paragraph-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Length "backdrop-scene-reading-button-padding" [] => "var(--tabard-space-3, 5px)";
        Color "backdrop-scene-reading-button-border" ["--workspace-rule"] => "var(--tabard-color-surface-2, #444d3e)";
        FontFamily "backdrop-scene-selection-font" [] => "var(--tabard-font-reading, Roboto),sans-serif";
        Length "backdrop-scene-selection-font-size" [] => "18px";
        Color "backdrop-scene-diagnostic-text" [] => "var(--tabard-color-danger, #dca494)";
        Color "backdrop-scene-reading-stacked-border-top" ["--workspace-rule"] => "var(--tabard-color-surface-2, #444d3e)";
    ],
};
