// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control tokens of `instrument.css`, in stylesheet order. One line per thing the
// sheet paints or measures: kind, name, legacy variables, then the default.

/// `instrument.css` and its control tokens.
pub const WORKSHOP_INSTRUMENT: ControlSheet = ControlSheet {
    name: "workshop-instrument",
    label: "Workshop instrument",
    file: "instrument.css",
    prefix: WORKSHOP_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        Color "instrument-canvas-background" ["--workspace-canvas"] => "var(--tabard-color-bg)";
        Length "instrument-heading-1-font-size" [] => "18px";
        Length "instrument-heading-2-font-size" [] => "var(--tabard-font-interface-size, 15px)";
        Length "instrument-heading-3-font-size" [] => "var(--tabard-font-interface-size, 13px)";
        Color "instrument-subtitle-text" ["--workspace-muted"] => "var(--tabard-color-text-dim)";
        Length "instrument-mark-font-size" [] => "20px";
        Color "instrument-mark-background" ["--workspace-accent"] => "var(--tabard-color-primary)";
        Color "instrument-mark-text" ["--workspace-accent-ink"] => "var(--tabard-color-on-primary)";
        Length "instrument-theme-editor-padding" [] => "0 var(--tabard-space-6, 14px) var(--tabard-space-6, 16px)";
        Color "instrument-theme-editor-background" ["--workspace-surface"] => "var(--tabard-color-surface)";
        Color "instrument-theme-editor-border" ["--workspace-rule"] => "var(--tabard-color-surface-2)";
        Color "instrument-preview-area-background" ["--workspace-canvas"] => "var(--tabard-color-bg)";
        Length "instrument-mode-picker-gap" [] => "var(--tabard-space-2, 4px)";
        Length "instrument-specimen-card-padding" [] => "0 var(--tabard-space-5, 12px) var(--tabard-space-5, 12px)";
        Color "instrument-specimen-card-header-background" ["--workspace-canvas"] => "var(--tabard-color-bg)";
        Color "instrument-specimen-border" ["--workspace-rule"] => "var(--tabard-color-surface-2)";
        Color "instrument-muted-text" ["--workspace-muted"] => "var(--tabard-color-text-dim)";
        Length "instrument-muted-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Color "instrument-value-text" ["--workspace-ink"] => "var(--tabard-color-text)";
        Length "instrument-seed-button-padding" [] => "var(--tabard-space-3, 6px) var(--tabard-space-4, 8px)";
        Color "instrument-seed-value-border" ["--workspace-rule"] => "var(--tabard-color-surface-2)";
        Length "instrument-seed-value-padding" [] => "var(--tabard-space-3, 6px)";
        Color "instrument-swatch-border" ["--workspace-rule"] => "var(--tabard-color-surface-2)";
        Color "instrument-text-input-background" ["--workspace-control"] => "var(--tabard-color-surface-2)";
        Color "instrument-text-input-text" ["--workspace-ink"] => "var(--tabard-color-text)";
        Color "instrument-text-input-border" ["--workspace-rule"] => "var(--tabard-color-surface-2)";
        FontFamily "instrument-text-input-font" [] => "var(--tabard-font-interface, sans-serif)";
        FontFamily "instrument-code-input-font" [] => "var(--tabard-font-code, monospace)";
        Color "instrument-slider-track-background" ["--workspace-control"] => "var(--tabard-color-surface-2)";
        Color "instrument-slider-track-border" ["--workspace-rule"] => "var(--tabard-color-surface-2)";
        Color "instrument-slider-thumb-background" ["--workspace-accent"] => "var(--tabard-color-primary)";
        Color "instrument-slider-thumb-border" ["--workspace-surface"] => "var(--tabard-color-surface)";
        Color "instrument-application-canvas-border" ["--workspace-rule"] => "var(--tabard-color-surface-2)";
        Length "instrument-stylesheet-panel-padding-top" [] => "var(--tabard-space-5, 12px)";
        Color "instrument-stylesheet-panel-border" ["--workspace-rule"] => "var(--tabard-color-surface-2)";
        Color "instrument-palette-text-text" ["--workspace-muted"] => "var(--tabard-color-text-dim)";
        Length "instrument-palette-hex-font-size" [] => "var(--tabard-font-label-size, 11px)";
        Length "instrument-footer-padding" [] => "var(--tabard-space-4, 8px) var(--tabard-space-6, 14px)";
        Color "instrument-footer-text" ["--workspace-muted"] => "var(--tabard-color-text-dim)";
        Color "instrument-footer-background" ["--workspace-surface"] => "var(--tabard-color-surface)";
        Color "instrument-footer-border" ["--workspace-rule"] => "var(--tabard-color-surface-2)";
        Color "instrument-typography-pressed-background" ["--workspace-selected"] => "var(--tabard-color-tertiary)";
        Color "instrument-typography-pressed-text" ["--workspace-selected-ink"] => "var(--tabard-color-on-tertiary)";
        Color "instrument-theme-editor-narrow-border-bottom" ["--workspace-rule"] => "var(--tabard-color-surface-2)";
    ],
};
