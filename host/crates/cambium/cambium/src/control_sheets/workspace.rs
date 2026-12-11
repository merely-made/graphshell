// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control tokens of `instrument.css`, in stylesheet order. One line per thing the
// sheet paints or measures: kind, name, legacy variables, then the default.

/// `instrument.css` and its control tokens.
pub const WORKSPACE: ControlSheet = ControlSheet {
    name: "workspace",
    label: "Workspace",
    file: "instrument.css",
    prefix: CAMBIUM_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        Color "workspace-text" ["--workspace-ink"] => "var(--tabard-color-text)";
        Color "workspace-background" ["--workspace-canvas"] => "var(--tabard-color-bg)";
        FontFamily "workspace-font" [] => "var(--tabard-font-interface, var(--workspace-font-interface, sans-serif)), var(--workspace-font-interface, sans-serif)";
        Length "workspace-font-size" [] => "var(--tabard-font-interface-size, 14px)";
        Number "workspace-line-height" [] => "var(--tabard-font-interface-line-height, 1.4)";
        Length "workspace-title-bar-padding-top" [] => "var(--tabard-space-4, 9px)";
        Length "workspace-title-bar-padding-bottom" [] => "var(--tabard-space-4, 9px)";
        Color "workspace-title-bar-background" ["--workspace-surface"] => "var(--tabard-color-surface)";
        Color "workspace-title-bar-text" ["--workspace-ink"] => "var(--tabard-color-text)";
        Color "workspace-title-bar-border-bottom" ["--workspace-accent"] => "var(--tabard-color-primary)";
        Color "workspace-button-text" ["--workspace-ink"] => "var(--tabard-color-text)";
        Color "workspace-button-background" ["--workspace-control"] => "var(--tabard-color-surface-2)";
        Color "workspace-button-border" ["--workspace-rule"] => "var(--tabard-color-surface-2)";
        Length "workspace-button-padding" [] => "var(--tabard-space-3, 5px) var(--tabard-space-4, 9px)";
        Length "workspace-button-min-height" [] => "var(--tabard-control-2, 30px)";
        FontFamily "workspace-button-font" [] => "var(--tabard-font-interface, var(--workspace-font-interface, sans-serif)), var(--workspace-font-interface, sans-serif)";
        Length "workspace-button-font-size" [] => "var(--tabard-font-interface-size, 13px)";
        Color "workspace-button-hover-border" ["--workspace-accent"] => "var(--tabard-color-primary)";
        Color "workspace-focus-outline" ["--workspace-focus"] => "var(--tabard-color-secondary)";
        Color "workspace-button-pressed-background" ["--workspace-selected"] => "var(--tabard-color-tertiary)";
        Color "workspace-button-pressed-text" ["--workspace-selected-ink"] => "var(--tabard-color-on-tertiary)";
        Color "workspace-button-pressed-border" ["--workspace-accent"] => "var(--tabard-color-primary)";
        Color "workspace-primary-button-text" ["--workspace-accent-ink"] => "var(--tabard-color-on-primary)";
        Color "workspace-primary-button-background" ["--workspace-accent"] => "var(--tabard-color-primary)";
        Color "workspace-primary-button-border" ["--workspace-accent"] => "var(--tabard-color-primary)";
        Length "workspace-pane-header-gap" [] => "var(--tabard-space-4, 8px)";
        Length "workspace-pane-header-padding" [] => "var(--tabard-space-4, 9px) var(--workspace-padding, var(--tabard-space-5, 12px))";
        Color "workspace-pane-header-background" ["--workspace-surface"] => "var(--tabard-color-surface)";
        Color "workspace-pane-header-text" ["--workspace-ink"] => "var(--tabard-color-text)";
        Color "workspace-pane-header-border-bottom" ["--workspace-rule"] => "var(--tabard-color-surface-2)";
        Color "workspace-pane-header-active-border-bottom" ["--workspace-accent"] => "var(--tabard-color-primary)";
        Color "workspace-pane-title-selected-text" ["--workspace-accent-text"] => "var(--tabard-color-accent, var(--tabard-color-primary))";
        FontFamily "workspace-pane-title-font" [] => "var(--tabard-font-label, var(--tabard-font-interface, var(--workspace-font-interface, sans-serif))), var(--workspace-font-interface, sans-serif)";
        Length "workspace-pane-title-font-size" [] => "var(--tabard-font-label-size, 14px)";
        Number "workspace-pane-title-line-height" [] => "var(--tabard-font-label-line-height, 1.3)";
        Color "workspace-pane-context-text" ["--workspace-muted"] => "var(--tabard-color-text-dim)";
        Length "workspace-pane-context-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Length "workspace-pane-actions-gap" [] => "var(--tabard-space-3, 6px)";
        Length "workspace-pane-state-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Color "workspace-pane-state-text" ["--workspace-muted"] => "var(--tabard-color-text-dim)";
        Color "workspace-pane-state-dirty-text" [] => "var(--tabard-color-danger)";
        Color "workspace-pane-state-selected-text" ["--workspace-accent-text"] => "var(--tabard-color-accent, var(--tabard-color-primary))";
        Color "workspace-tabbar-background" ["--workspace-surface"] => "var(--tabard-color-surface)";
        Color "workspace-tabbar-border-bottom" ["--workspace-rule"] => "var(--tabard-color-surface-2)";
        Color "workspace-tab-text" ["--workspace-ink"] => "var(--tabard-color-text)";
        Color "workspace-tab-background" ["--workspace-surface"] => "var(--tabard-color-surface)";
        Color "workspace-tab-active-text" ["--workspace-selected-ink"] => "var(--tabard-color-on-tertiary)";
        Color "workspace-tab-active-background" ["--workspace-selected"] => "var(--tabard-color-tertiary)";
        Color "workspace-content-text" ["--workspace-ink"] => "var(--tabard-color-text)";
        Color "workspace-content-background" ["--workspace-surface"] => "var(--tabard-color-surface)";
        Color "workspace-divider-background" ["--workspace-rule"] => "var(--tabard-color-surface-2)";
        Length "workspace-button-coarse-min-height" [] => "var(--tabard-control-3, 44px)";
    ],
};
