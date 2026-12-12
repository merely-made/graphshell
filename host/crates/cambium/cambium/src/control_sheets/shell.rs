// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control tokens of `shell.css`, in stylesheet order. One line per thing the
// sheet paints or measures: kind, name, legacy variables, then the default.

/// `shell.css` and its control tokens.
pub const SHELL: ControlSheet = ControlSheet {
    name: "shell",
    label: "Shell",
    file: "shell.css",
    prefix: CAMBIUM_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        Length "shell-toolbar-gap" [] => "var(--tabard-space-1, 2px)";
        Length "shell-toolbar-padding" [] => "var(--tabard-space-2, 3px) var(--tabard-space-3, 6px)";
        Length "shell-toolbar-group-gap" [] => "var(--tabard-space-1, 2px)";
        Length "shell-control-radius" [] => "var(--tabard-radius-2, 4px)";
        FontFamily "shell-control-font" [] => "var(--tabard-font-interface, inherit)";
        Length "shell-control-font-size" ["--shell-font-size"] => "var(--tabard-font-interface-size, 13px)";
        Number "shell-control-line-height" [] => "var(--tabard-font-interface-line-height, 1.35)";
        Length "shell-control-min-height" ["--shell-control-size"] => "var(--tabard-control-2, 28px)";
        Length "shell-control-padding" [] => "var(--tabard-space-2, 3px) var(--tabard-space-3, 6px)";
        Color "shell-control-pressed-background" ["--shell-selection"] => "var(--tabard-color-surface-2, #263640)";
        Color "shell-control-pressed-text" ["--shell-foreground"] => "inherit";
        Length "shell-popup-padding" [] => "var(--tabard-space-4, 8px)";
        Color "shell-popup-background" ["--shell-background"] => "var(--tabard-color-surface, #17232b)";
        Color "shell-popup-text" ["--shell-foreground"] => "var(--tabard-color-text, #dce3e8)";
        Color "shell-popup-border" ["--shell-rule"] => "var(--tabard-color-border, #637581)";
        Length "shell-popup-radius" [] => "var(--tabard-radius-3, 6px)";
        Length "shell-popup-row-min-height" ["--shell-row-height"] => "var(--tabard-control-2, 28px)";
        Length "source-binding-padding" [] => "var(--tabard-space-2, 3px) var(--tabard-space-3, 6px)";
        Color "source-binding-text" ["--shell-foreground"] => "inherit";
        Color "source-binding-border-bottom" ["--shell-rule"] => "var(--tabard-color-border, #637581)";
        Length "source-binding-content-gap" [] => "var(--tabard-space-4, 8px)";
        Length "source-binding-affordance-font-size" ["--shell-label-size"] => "var(--tabard-font-label-size, 12px)";
        Length "shell-summary-gap" [] => "var(--tabard-space-1, 2px)";
        Length "shell-paged-range-padding" [] => "var(--tabard-space-2, 3px) var(--tabard-space-3, 6px)";
        Length "shell-paged-range-min-height" ["--shell-row-height"] => "var(--tabard-control-2, 28px)";
        Length "shell-paged-range-font-size" ["--shell-label-size"] => "var(--tabard-font-label-size, 12px)";
        Length "shell-detail-font-size" ["--shell-label-size"] => "var(--tabard-font-label-size, 12px)";
        Length "document-rail-tab-font-size" ["--shell-font-size"] => "var(--tabard-font-interface-size, 13px)";
        Length "document-rail-tab-padding" [] => "var(--tabard-space-2, 4px) var(--tabard-space-4, 9px)";
        Length "document-rail-close-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Length "activity-rail-width" ["--shell-rail-width"] => "56px";
        Length "activity-rail-padding" [] => "var(--tabard-space-2, 4px)";
        Length "activity-rail-gap" [] => "var(--tabard-space-4, 8px)";
        Color "activity-rail-background" ["--shell-background"] => "var(--tabard-color-surface, #17232b)";
        Color "activity-rail-text" ["--shell-foreground"] => "var(--tabard-color-text, #dce3e8)";
        Color "activity-rail-border-right" ["--shell-rule"] => "var(--tabard-color-border, #637581)";
        Length "activity-rail-group-gap" [] => "var(--tabard-space-1, 2px)";
        Length "activity-rail-control-min-height" ["--shell-activity-size"] => "var(--tabard-control-3, 46px)";
        Length "activity-rail-control-padding" [] => "var(--tabard-space-2, 4px) 0";
        Length "activity-rail-content-gap" [] => "var(--tabard-space-2, 3px)";
        Length "activity-rail-mark-font-size" ["--shell-activity-mark-size"] => "18px";
        Length "activity-rail-caption-font-size" ["--shell-activity-caption-size"] => "var(--tabard-font-label-size, 11px)";
        Length "shell-documents-width" ["--shell-document-width"] => "144px";
        Length "shell-documents-padding" [] => "var(--tabard-space-4, 8px) var(--tabard-space-2, 4px)";
        Color "shell-documents-background" ["--shell-background"] => "var(--tabard-color-surface, #17232b)";
        Color "shell-documents-text" ["--shell-foreground"] => "var(--tabard-color-text, #dce3e8)";
        Color "shell-documents-border-right" ["--shell-rule"] => "var(--tabard-color-border, #637581)";
        Length "shell-document-group-gap" [] => "var(--tabard-space-1, 2px)";
        Length "shell-document-group-title-padding" [] => "var(--tabard-space-2, 4px)";
        Length "shell-document-group-title-font-size" ["--shell-label-size"] => "var(--tabard-font-label-size, 12px)";
        Length "shell-document-row-min-height" [] => "var(--tabard-control-2, 28px)";
        FontFamily "reading-surface-font" [] => "var(--tabard-font-reading, serif)";
        Length "reading-surface-font-size" [] => "var(--tabard-font-reading-size, 18px)";
        Number "reading-surface-line-height" [] => "var(--tabard-font-reading-line-height, 1.6)";
        Length "reading-copy-max-width" ["--shell-reading-measure"] => "36em";
        Length "reading-status-padding" [] => "var(--tabard-space-3, 6px) var(--tabard-space-4, 8px)";
        FontFamily "reading-status-font" [] => "var(--tabard-font-interface, sans-serif)";
        Length "reading-status-font-size" ["--shell-label-size"] => "var(--tabard-font-label-size, 12px)";
        FontFamily "shell-panel-font" [] => "var(--tabard-font-interface, sans-serif)";
        Length "shell-panel-font-size" [] => "var(--tabard-font-interface-size, 13px)";
        Number "shell-panel-line-height" [] => "var(--tabard-font-interface-line-height, 1.4)";
        Length "shell-panel-section-title-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Length "shell-panel-section-title-padding" [] => "var(--tabard-space-5, 10px) var(--tabard-space-5, 10px) var(--tabard-space-2, 4px)";
        Length "shell-panel-detail-row-gap" [] => "var(--tabard-space-4, 8px)";
        Length "shell-panel-detail-row-padding" [] => "var(--tabard-space-2, 3px) var(--tabard-space-5, 10px)";
        Length "shell-panel-detail-key-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Length "shell-panel-detail-value-font-size" [] => "var(--tabard-font-interface-size, 13px)";
        Length "shell-panel-lone-value-padding" [] => "var(--tabard-space-2, 3px) var(--tabard-space-5, 10px)";
        Length "shell-panel-list-row-font-size" [] => "var(--tabard-font-interface-size, 13px)";
        Length "shell-panel-list-row-padding" [] => "var(--tabard-space-2, 4px) var(--tabard-space-5, 10px)";
        Length "shell-panel-radio-min-height" [] => "var(--tabard-control-2, 26px)";
        Length "shell-panel-radio-font-size" [] => "var(--tabard-font-interface-size, 13px)";
        Length "shell-panel-radio-padding" [] => "var(--tabard-space-2, 3px) var(--tabard-space-5, 10px)";
        Length "shell-panel-button-min-height" [] => "var(--tabard-control-2, 28px)";
        FontFamily "shell-panel-button-font" [] => "var(--tabard-font-interface, sans-serif)";
        Length "shell-panel-button-font-size" [] => "var(--tabard-font-interface-size, 13px)";
        Length "shell-panel-button-padding" [] => "var(--tabard-space-2, 4px) var(--tabard-space-4, 7px)";
        Length "read-toolbar-font-size" [] => "var(--tabard-font-interface-size, 13px)";
        Length "read-toolbar-row-gap" [] => "var(--tabard-space-1, 2px)";
        Length "read-toolbar-row-min-height" [] => "var(--tabard-control-3, 32px)";
        Length "read-toolbar-value-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Length "read-toolbar-value-padding" [] => "0 var(--tabard-space-2, 4px)";
        Length "read-toolbar-find-padding-top" [] => "var(--tabard-space-1, 2px)";
        Length "read-toolbar-query-min-height" [] => "var(--tabard-control-2, 28px)";
        Length "read-toolbar-query-padding" [] => "var(--tabard-space-2, 3px) var(--tabard-space-3, 6px)";
        Length "read-toolbar-query-radius" [] => "var(--tabard-radius-2, 4px)";
        Length "read-toolbar-result-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Length "read-toolbar-result-padding" [] => "0 var(--tabard-space-2, 4px)";
        Color "toggle-checked-background" [] => "rgba(128, 128, 128, 0.35)";
        Length "radio-gap" [] => "var(--tabard-space-4, 8px)";
        Color "range-scrubber-track-background" [] => "var(--tabard-color-border-strong, currentColor)";
        Color "range-scrubber-thumb-background" [] => "var(--tabard-color-primary, currentColor)";
        Length "range-scrubber-pin-font-size" [] => "var(--tabard-font-label-size, 11px)";
        Length "read-toolbar-header-gap" [] => "var(--tabard-space-2, 4px)";
        Length "read-toolbar-header-min-height" [] => "var(--tabard-control-3, 32px)";
        Length "read-toolbar-header-control-padding" [] => "var(--tabard-space-2, 3px) var(--tabard-space-4, 7px)";
        Length "relationship-preview-padding" [] => "var(--tabard-space-4, 8px)";
        Length "relationship-preview-font-size" [] => "var(--tabard-font-interface-size, 13px)";
        Length "relationship-preview-kind-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Length "relationship-preview-address-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Length "relationship-preview-header-gap" [] => "var(--tabard-space-3, 6px)";
        Color "scope-controls-border" ["--shell-rule"] => "var(--tabard-color-border, #637581)";
        Length "scope-controls-radius" [] => "var(--tabard-radius-4, 7px)";
        Color "scope-controls-background" ["--shell-background"] => "var(--tabard-color-surface, #17232b)";
        Length "scope-controls-button-font-size" [] => "var(--tabard-font-interface-size, 14px)";
        Length "scope-tooltip-padding" [] => "var(--tabard-space-3, 6px) var(--tabard-space-4, 9px)";
        Length "scope-tooltip-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Color "scope-tooltip-background" ["--shell-background"] => "var(--tabard-color-surface, #17232b)";
        Color "scope-tooltip-text" ["--shell-foreground"] => "var(--tabard-color-text, #dce3e8)";
        Color "scope-tooltip-border" ["--shell-rule"] => "var(--tabard-color-border, #637581)";
        Length "scope-tooltip-radius" [] => "var(--tabard-radius-2, 4px)";
        Length "scope-trail-gap" [] => "var(--tabard-space-3, 5px)";
        Color "scope-trail-text" ["--shell-foreground"] => "var(--tabard-color-text, #dce3e8)";
        Length "scope-trail-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Length "scope-trail-button-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Length "scope-trail-button-min-height" [] => "var(--tabard-control-1, 20px)";
        Length "scope-trail-button-padding" [] => "0 var(--tabard-space-2, 3px)";
        Length "read-identity-gap" [] => "var(--tabard-space-3, 6px)";
        Length "read-identity-font-size" ["--shell-label-size"] => "var(--tabard-font-label-size, 12px)";
        Length "read-identity-emblem-padding" [] => "0 5px";
        Color "read-identity-emblem-border" ["--shell-rule"] => "currentColor";
        Length "read-identity-emblem-radius" [] => "3px";
        Length "read-identity-emblem-font-size" [] => "11px";
        Color "read-identity-warn-text" [] => "var(--tabard-color-danger, currentColor)";
        Length "document-rail-tab-close-min-height" [] => "var(--tabard-control-1, 20px)";
        Length "document-rail-frisket-tab-padding" [] => "var(--tabard-space-2, 3px) var(--tabard-space-4, 8px)";
        Length "document-rail-frisket-tab-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Color "document-rail-frisket-tab-text" ["--shell-foreground"] => "var(--tabard-color-text, #dce3e8)";
        Color "document-rail-frisket-tab-active-text" ["--shell-accent"] => "var(--tabard-color-accent, #d3b66c)";
        Color "document-rail-frisket-tab-active-background" ["--shell-background"] => "transparent";
        Color "document-rail-frisket-tab-active-border-bottom" ["--shell-accent"] => "var(--tabard-color-accent, #d3b66c)";
        Length "focus-card-padding" [] => "var(--tabard-space-5, 12px)";
        Color "focus-card-text" ["--shell-foreground"] => "var(--tabard-color-text, #dce3e8)";
        Color "focus-card-background" ["--shell-background"] => "var(--tabard-color-surface, #17232b)";
        Color "focus-card-border" ["--shell-rule"] => "var(--tabard-color-border, #637581)";
        Length "focus-card-radius" [] => "var(--tabard-radius-4, 8px)";
        Length "focus-card-font-size" [] => "var(--tabard-font-interface-size, 13px)";
        Length "focus-card-header-gap" [] => "var(--tabard-space-4, 8px)";
        Length "focus-card-title-font-size" [] => "var(--tabard-font-interface-size, 15px)";
        Length "focus-card-note-font-size" [] => "var(--tabard-font-label-size, 11px)";
        Length "focus-card-context-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Length "focus-card-subtitle-font-size" [] => "var(--tabard-font-label-size, 11px)";
        Length "focus-card-excerpt-font-size" [] => "var(--tabard-font-interface-size, 14px)";
        Length "focus-card-related-gap" [] => "var(--tabard-space-2, 3px)";
        Length "focus-card-actions-gap" [] => "var(--tabard-space-3, 5px)";
        Length "focus-card-deck-gap" [] => "var(--tabard-space-5, 10px)";
        Color "forme-swatch-border" ["--shell-rule"] => "var(--tabard-color-border, #637581)";
        Length "forme-swatch-radius" [] => "var(--tabard-radius-3, 6px)";
        Length "forme-swatch-cell-padding" [] => "var(--tabard-space-3, 6px)";
        Color "forme-swatch-cell-border" ["--shell-rule"] => "var(--tabard-color-border, #637581)";
        Color "forme-swatch-cell-background" ["--shell-background"] => "var(--tabard-color-surface, #17232b)";
        Color "forme-swatch-cell-focused-background" ["--shell-selection"] => "var(--tabard-color-surface-2, #263b49)";
        Length "forme-swatch-tabs-gap" [] => "var(--tabard-space-1, 2px)";
        Length "forme-swatch-tab-min-height" [] => "var(--tabard-control-2, 24px)";
        Length "forme-swatch-tab-padding" [] => "var(--tabard-space-1, 2px) var(--tabard-space-2, 4px)";
        Length "forme-swatch-tab-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Length "forme-swatch-passage-font-size" [] => "var(--tabard-font-label-size, 12px)";
        Length "forme-swatch-focus-font-size" [] => "var(--tabard-font-label-size, 10px)";
        Length "scope-field-gap" [] => "var(--tabard-space-1, 1px)";
        Length "scope-field-padding" [] => "var(--tabard-space-1, 1px)";
        Color "scope-field-border" ["--shell-rule"] => "var(--tabard-color-border, #637581)";
        Length "scope-field-radius" [] => "var(--tabard-radius-3, 5px)";
        Color "scope-field-background" ["--shell-background"] => "var(--tabard-color-surface, #17232b)";
        Color "scope-field-text" ["--shell-foreground"] => "var(--tabard-color-text, #dce3e8)";
        Length "scope-field-control-min-width" ["--scope-field-target"] => "26px";
        Length "scope-field-control-min-height" ["--scope-field-target"] => "var(--tabard-control-2, 26px)";
        Length "scope-field-control-padding" [] => ".23em .54em";
        Length "scope-field-control-radius" [] => "var(--tabard-radius-2, 3px)";
        Color "scope-field-control-hover-background" ["--shell-selection"] => "var(--tabard-color-surface-2, #263640)";
    ],
};
