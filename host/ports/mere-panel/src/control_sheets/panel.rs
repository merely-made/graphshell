// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control tokens of `panel.css`, in stylesheet order. One line per thing the
// sheet paints or measures: kind, name, legacy variables, then the default.

/// `panel.css` and its control tokens.
pub const PANEL: ControlSheet = ControlSheet {
    name: "panel",
    label: "Panel",
    file: "panel.css",
    prefix: MERE_PANEL_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        FontFamily "page-font" [] => "var(--tabard-font-interface, system-ui, sans-serif)";
        Color "page-text" [] => "var(--tabard-color-text, #23352f)";
        Color "page-background" [] => "var(--tabard-color-bg, #f4f4ea)";
        Color "window-title-bar-background" [] => "var(--tabard-color-primary, #223d35)";
        Color "window-title-bar-text" [] => "var(--tabard-color-bg, #f4f4ea)";
        Color "main-text" [] => "var(--tabard-color-text, #23352f)";
        Color "main-background" [] => "var(--tabard-color-bg, #f4f4ea)";
        Length "main-padding" [] => "var(--tabard-space-6, 14px) var(--tabard-space-7, 22px)";
        Length "section-heading-font-size" [] => "23px";
        Length "subsection-heading-font-size" [] => "var(--tabard-font-interface-size, 15px)";
        Length "access-button-padding" [] => "var(--tabard-space-3, 6px) var(--tabard-space-5, 10px)";
        Color "access-button-background" [] => "var(--tabard-color-surface, #e2e9de)";
        Color "access-button-text" [] => "var(--tabard-color-text, #193c30)";
        Color "access-button-border" [] => "var(--tabard-color-border, #778d80)";
        Length "session-gap" [] => "var(--tabard-space-4, 7px)";
        Length "session-padding" [] => "var(--tabard-space-1, 2px) 0";
        Length "session-state-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Color "session-state-text" [] => "var(--tabard-color-text-dim, #4c675a)";
        Color "session-step-text" [] => "var(--tabard-color-text, #193c30)";
        Color "session-step-background" [] => "var(--tabard-color-surface, #e2e9de)";
        Color "session-step-border" [] => "var(--tabard-color-border, #778d80)";
        Length "session-step-padding" [] => "var(--tabard-space-1, 2px) var(--tabard-space-3, 6px)";
        Color "graph-navigation-background" [] => "var(--tabard-color-bg, #f4f4ea)";
        Length "graph-nav-row-gap" [] => "var(--tabard-space-3, 6px)";
        Color "graph-location-background" [] => "var(--tabard-color-surface, #fffef8)";
        Color "graph-location-border" [] => "var(--tabard-color-border, #778d80)";
        Length "graph-location-padding" [] => "var(--tabard-space-3, 6px) var(--tabard-space-4, 8px)";
        Length "graph-button-padding" [] => "var(--tabard-space-2, 4px) var(--tabard-space-4, 7px)";
        Color "graph-dropdown-background" [] => "var(--tabard-color-bg, #f4f4ea)";
        Color "saved-record-background" [] => "var(--tabard-color-surface, #fffef8)";
        Color "saved-record-border" [] => "var(--tabard-color-border, #778d80)";
        Length "saved-record-padding" [] => "var(--tabard-space-4, 8px) var(--tabard-space-5, 12px)";
    ],
};
