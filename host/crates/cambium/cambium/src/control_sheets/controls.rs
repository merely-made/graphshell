// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control tokens of `controls.css`, in stylesheet order. One line per thing the
// sheet paints or measures: kind, name, legacy variables, then the default.
// The sheet reads no variable from before control tokens, so no line lists one.

/// `controls.css` and its control tokens: the base widgets' styling.
pub const CONTROLS: ControlSheet = ControlSheet {
    name: "controls",
    label: "Controls",
    file: "controls.css",
    prefix: CAMBIUM_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        Color "setting-label-text" [] => "var(--tabard-color-text-dim, #5d6879)";
        Length "setting-label-font-size" [] => "0.85rem";
        Length "setting-row-gap" [] => "var(--tabard-space-3, 0.35rem)";
        Length "setting-editor-gap" [] => "var(--tabard-space-3, 0.35rem)";
        Color "setting-unsupported-text" [] => "var(--tabard-color-text-disabled, #9aa3b1)";
        Color "text-field-background" [] => "var(--tabard-color-surface, #ffffff)";
        Color "text-field-border" [] => "var(--tabard-color-border-strong, #8b96a8)";
        Color "text-field-text" [] => "var(--tabard-color-text, #202733)";
        Length "text-field-padding" [] => "var(--tabard-space-4, 0.5rem) var(--tabard-space-5, 0.75rem)";
        Length "text-field-multiline-min-height" [] => "5rem";
        Color "list-row-hover-background" [] => "var(--tabard-color-surface-hover, #e8eef8)";
        Color "choice-row-text" [] => "var(--tabard-color-text, #33415a)";
        Length "choice-row-padding" [] => "var(--tabard-space-2, 0.25rem) 0";
        Length "selection-bar-gap" [] => "var(--tabard-space-2, 0.25rem)";
        Color "selection-item-background" [] => "var(--tabard-color-surface, #ffffff)";
        Color "selection-item-border" [] => "var(--tabard-color-border-strong, #8b96a8)";
        Length "selection-item-padding" [] => "var(--tabard-space-3, 0.4rem) var(--tabard-space-5, 0.7rem)";
        Color "selection-item-selected-background" [] => "var(--tabard-color-surface-hover, #e8eef8)";
        Color "selection-item-selected-border" [] => "var(--tabard-color-primary, #3568b8)";
        Color "selection-item-disabled-text" [] => "var(--tabard-color-text-disabled, #9aa3b1)";
        Length "selection-disabled-reason-font-size" [] => "0.8em";
        Color "tab-bar-border-bottom" [] => "var(--tabard-color-border, #cdd3de)";
        Length "filter-chip-radius" [] => "999px";
        Color "reorder-note-text" [] => "var(--tabard-color-text-dim, #5d6879)";
        Length "reorder-note-font-size" [] => "0.85rem";
        Color "reorder-item-background" [] => "var(--tabard-color-surface, #ffffff)";
        Color "reorder-item-border" [] => "var(--tabard-color-border, #cdd3de)";
        Length "reorder-item-gap" [] => "var(--tabard-space-5, 0.75rem)";
        Length "reorder-item-padding" [] => "var(--tabard-space-4, 0.6rem) var(--tabard-space-5, 0.75rem)";
        Color "reorder-item-dragging-background" [] => "var(--tabard-color-surface-hover, #e8eef8)";
        Color "reorder-item-dragging-border" [] => "var(--tabard-color-primary, #3568b8)";
        Color "reorder-position-text" [] => "var(--tabard-color-text-dim, #5d6879)";
        Length "reorder-position-font-size" [] => "0.8rem";
        Color "reorder-drop-indicator-background" [] => "var(--tabard-color-primary, #3568b8)";
        Length "disclosure-trigger-padding" [] => "var(--tabard-space-3, 0.4rem) 0";
        Color "disclosure-panel-border-left" [] => "var(--tabard-color-border, #cdd3de)";
        Length "disclosure-panel-padding" [] => "var(--tabard-space-3, 0.4rem) var(--tabard-space-5, 0.75rem) var(--tabard-space-5, 0.75rem)";
        Color "accordion-border-top" [] => "var(--tabard-color-border, #cdd3de)";
        Color "accordion-item-border-bottom" [] => "var(--tabard-color-border, #cdd3de)";
        Color "tree-view-border" [] => "var(--tabard-color-border, #cdd3de)";
        Length "tree-view-padding" [] => "var(--tabard-space-3, 0.35rem)";
        Length "tree-group-padding-left" [] => "var(--tabard-space-6, 1.1rem)";
        Length "tree-item-radius" [] => "var(--tabard-radius-2, 0.2rem)";
        Length "tree-item-padding" [] => "var(--tabard-space-2, 0.25rem) var(--tabard-space-3, 0.4rem)";
        Color "tree-item-active-background" [] => "var(--tabard-color-surface-hover, #e8eef8)";
        Length "summary-body-gap" [] => "var(--tabard-space-2, 0.2rem)";
        Color "summary-eyebrow-text" [] => "var(--tabard-color-text-dim, #5d6879)";
        Length "summary-eyebrow-font-size" [] => "0.75rem";
        Color "summary-description-text" [] => "var(--tabard-color-text-dim, #5d6879)";
        Length "summary-facts-gap" [] => "var(--tabard-space-6, 1rem)";
        Length "summary-fact-font-size" [] => "0.8rem";
        Color "summary-fact-term-text" [] => "var(--tabard-color-text-dim, #5d6879)";
        Color "select-list-background" [] => "var(--tabard-color-surface, #ffffff)";
        Color "select-list-border" [] => "var(--tabard-color-border-strong, #8b96a8)";
        Length "select-option-padding" [] => "var(--tabard-space-4, 0.5rem) var(--tabard-space-5, 0.75rem)";
        Color "slider-track-background" [] => "var(--tabard-color-border, #cdd3de)";
        Color "slider-thumb-background" [] => "var(--tabard-color-primary, #3568b8)";
        Color "slider-thumb-border" [] => "var(--tabard-color-primary, #234b88)";
        Color "scrubber-track-background" [] => "var(--tabard-color-border, #cdd3de)";
        Color "scrubber-thumb-background" [] => "var(--tabard-color-primary, #3568b8)";
        Color "scrubber-thumb-border" [] => "var(--tabard-color-primary, #234b88)";
        Length "scrubber-pin-font-size" [] => "0.7rem";
        Color "scrubber-disabled-reason-text" [] => "var(--tabard-color-text-dim, #5d6879)";
        Length "scrubber-disabled-reason-font-size" [] => "0.75rem";
        Color "action-list-border" [] => "var(--tabard-color-border-strong, #8b96a8)";
        Color "action-list-query-border-bottom" [] => "var(--tabard-color-border, #cdd3de)";
        Color "action-list-query-text" [] => "var(--tabard-color-text-dim, #5d6879)";
        Length "action-list-query-padding" [] => "var(--tabard-space-4, 0.5rem) var(--tabard-space-5, 0.75rem)";
        Length "action-item-padding" [] => "var(--tabard-space-4, 0.5rem) var(--tabard-space-5, 0.75rem)";
        Color "action-item-selected-background" [] => "var(--tabard-color-surface-hover, #e8eef8)";
        Color "action-item-selected-bar" [] => "var(--tabard-color-primary, #3568b8)";
        Color "action-item-disabled-text" [] => "var(--tabard-color-text-disabled, #9aa3b1)";
        Color "command-surface-background" [] => "var(--tabard-color-surface, #ffffff)";
        Color "command-surface-border" [] => "var(--tabard-color-border-strong, #8b96a8)";
        Color "command-query-border-bottom" [] => "var(--tabard-color-border, #cdd3de)";
        Color "command-query-text" [] => "var(--tabard-color-text-dim, #5d6879)";
        Length "command-query-padding" [] => "var(--tabard-space-4, 0.5rem) var(--tabard-space-5, 0.75rem)";
        Length "command-item-gap" [] => "var(--tabard-space-4, 0.5rem)";
        Length "command-item-padding" [] => "var(--tabard-space-4, 0.5rem) var(--tabard-space-5, 0.75rem)";
        Color "command-item-selected-background" [] => "var(--tabard-color-surface-hover, #e8eef8)";
        Color "command-item-selected-bar" [] => "var(--tabard-color-primary, #3568b8)";
        Color "command-item-disabled-text" [] => "var(--tabard-color-text-disabled, #9aa3b1)";
        Length "command-disabled-reason-font-size" [] => "0.8em";
        Color "command-shortcut-text" [] => "var(--tabard-color-text-dim, #5d6879)";
        Color "command-submenu-background" [] => "var(--tabard-color-surface, #ffffff)";
        Color "command-submenu-border" [] => "var(--tabard-color-border-strong, #8b96a8)";
        Color "overlay-surface-panel-background" [] => "var(--tabard-color-surface, #ffffff)";
        Color "overlay-surface-panel-border" [] => "var(--tabard-color-border-strong, #8b96a8)";
        Shadow "overlay-surface-panel-shadow" [] => "0 0.35rem 1rem rgba(24, 32, 48, 0.18)";
        Color "detail-popover-trigger-background" [] => "var(--tabard-color-surface, #ffffff)";
        Color "detail-popover-trigger-border" [] => "var(--tabard-color-border-strong, #8b96a8)";
        Length "detail-popover-trigger-radius" [] => "var(--tabard-radius-2, 4px)";
        Length "detail-popover-trigger-padding" [] => "var(--tabard-space-4, 0.45rem) var(--tabard-space-5, 0.75rem)";
        Length "detail-popover-body-gap" [] => "var(--tabard-space-4, 0.5rem)";
        Length "detail-popover-body-padding" [] => "var(--tabard-space-5, 0.75rem)";
        Color "menu-list-background" [] => "var(--tabard-color-surface, #ffffff)";
        Color "menu-list-border" [] => "var(--tabard-color-border-strong, #8b96a8)";
        Length "menu-row-padding" [] => "var(--tabard-space-3, 0.4rem) var(--tabard-space-5, 0.75rem)";
        Color "menu-row-active-background" [] => "var(--tabard-color-surface-hover, #e8eef8)";
        Color "data-grid-border" [] => "var(--tabard-color-border, #cdd3de)";
        Color "data-grid-header-background" [] => "var(--tabard-color-surface-hover, #e8eef8)";
        Color "data-grid-header-border-bottom" [] => "var(--tabard-color-border, #cdd3de)";
        Length "data-grid-cell-padding" [] => "var(--tabard-space-2, 0.2rem) var(--tabard-space-3, 0.4rem)";
        Color "data-grid-row-odd-background" [] => "var(--tabard-color-surface-2, #f8f9fc)";
        Color "custom-leaf-outline" [] => "var(--tabard-color-border, #cdd3de)";
    ],
};
