// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control tokens of `frisket.css`, in stylesheet order. One line per thing the
// sheet paints or measures: kind, name, legacy variables, then the default.

/// `frisket.css` and its control tokens.
pub const FRISKET: ControlSheet = ControlSheet {
    name: "frisket",
    label: "Frisket",
    file: "frisket.css",
    prefix: CAMBIUM_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        Length "frisket-tabbar-padding" [] => "var(--tabard-space-2, 4px) var(--tabard-space-1, 2px) 0 var(--tabard-space-1, 2px)";
        Color "frisket-tabbar-background" [] => "var(--tabard-color-surface, #33333a)";
        Length "frisket-tab-padding" [] => "var(--tabard-space-4, 8px) var(--tabard-space-5, 10px)";
        Length "frisket-tab-font-size" [] => "var(--tabard-font-interface-size, 15px)";
        Color "frisket-tab-text" [] => "var(--tabard-color-text, #cccccc)";
        Color "frisket-tab-background" [] => "var(--tabard-color-bg, #2a2a30)";
        Color "frisket-tab-active-text" [] => "var(--tabard-color-text-header, #ffffff)";
        Color "frisket-tab-active-background" [] => "var(--tabard-color-surface-2, #4a4a55)";
        Length "frisket-close-padding" [] => "var(--tabard-space-2, 4px) 0";
        Length "frisket-close-font-size" [] => "var(--tabard-font-interface-size, 15px)";
        Color "frisket-close-text" [] => "var(--tabard-color-text-dim, #999999)";
        Color "frisket-content-background" [] => "var(--tabard-color-bg, #ffffff)";
        Color "frisket-divider-background" [] => "var(--tabard-color-border, #1a1a1f)";
    ],
};
