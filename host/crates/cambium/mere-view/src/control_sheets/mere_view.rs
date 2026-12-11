// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control tokens of `mere_view.css`, in stylesheet order. One line per thing the
// sheet paints or measures: kind, name, legacy variables, then the default.

/// `mere_view.css` and its control tokens.
pub const MERE_VIEW: ControlSheet = ControlSheet {
    name: "mere-view",
    label: "Mere view",
    file: "mere_view.css",
    prefix: MERE_VIEW_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        Length "title-font-size" [] => "1em";
        Length "container-radius" [] => "var(--tabard-radius-4, 10px)";
        Length "tier-controls-gap" [] => "var(--tabard-space-2, 4px)";
        Length "popover-radius" [] => "var(--tabard-radius-4, 8px)";
        Length "merge-gap" [] => "var(--tabard-space-2, 4px)";
        Length "merge-padding" [] => "var(--tabard-space-4, 8px)";
        Length "merge-radius" [] => "var(--tabard-radius-4, 10px)";
        Length "merge-title-font-size" [] => "1em";
        Length "merge-conflicts-gap" [] => "var(--tabard-space-4, 8px)";
        Length "merge-conflict-gap" [] => "var(--tabard-space-1, 2px)";
        Length "merge-dropped-padding" [] => "var(--tabard-space-6, 16px)";
        Length "merge-choices-gap" [] => "var(--tabard-space-2, 4px)";
        Length "merge-hand-padding" [] => "var(--tabard-space-1, 2px) var(--tabard-space-2, 4px)";
        Length "merge-hand-min-height" [] => "var(--tabard-control-2, 24px)";
    ],
};
