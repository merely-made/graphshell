// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control tokens of `status_bar.css`, in stylesheet order. One line per thing the
// sheet paints or measures: kind, name, legacy variables, then the default.

/// `status_bar.css` and its control tokens.
pub const STATUS_BAR: ControlSheet = ControlSheet {
    name: "status-bar",
    label: "Status bar",
    file: "status_bar.css",
    prefix: CAMBIUM_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        Length "status-bar-overflow-padding" [] => "var(--tabard-space-4, 8px)";
    ],
};
