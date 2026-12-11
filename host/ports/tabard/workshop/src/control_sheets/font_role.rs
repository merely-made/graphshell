// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control tokens of `font_role.css`, in stylesheet order. One line per thing the
// sheet paints or measures: kind, name, legacy variables, then the default.

/// `font_role.css` and its control tokens.
pub const FONT_ROLE: ControlSheet = ControlSheet {
    name: "font-role",
    label: "Font role",
    file: "font_role.css",
    prefix: WORKSHOP_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        Length "font-role-gap" [] => "var(--tabard-space-4, 8px)";
        Length "font-family-input-min-height" [] => "var(--tabard-control-2, 30px)";
        Length "font-family-input-padding" [] => "var(--tabard-space-3, 5px) var(--tabard-space-4, 8px)";
    ],
};
