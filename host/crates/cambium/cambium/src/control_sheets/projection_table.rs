// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control tokens of `projection_table.css`, in stylesheet order. One line per thing the
// sheet paints or measures: kind, name, legacy variables, then the default.

/// `projection_table.css` and its control tokens.
pub const PROJECTION_TABLE: ControlSheet = ControlSheet {
    name: "projection-table",
    label: "Projection table",
    file: "projection_table.css",
    prefix: CAMBIUM_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        Length "projection-table-gap" [] => "var(--tabard-space-3, 6px)";
        Length "projection-table-header-cell-padding" [] => "var(--tabard-space-2, 4px) var(--tabard-space-4, 8px)";
        Length "projection-table-key-priority-font-size" [] => "var(--tabard-font-label-size, 11px)";
        Length "projection-table-heading-cell-gap" [] => "var(--tabard-space-3, 6px)";
        Length "projection-table-cell-padding" [] => "var(--tabard-space-1, 2px) var(--tabard-space-4, 8px)";
        Length "projection-table-cell-content-gap" [] => "var(--tabard-space-3, 6px)";
        Length "projection-table-chip-padding" [] => "0 var(--tabard-space-3, 6px)";
        Length "projection-table-chip-radius" [] => "var(--tabard-radius-4, 8px)";
        Length "projection-table-bar-gap" [] => "var(--tabard-space-3, 6px)";
    ],
};
