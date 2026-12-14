// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control tokens of `title_bar.css`, in stylesheet order. One line per thing the
// sheet paints or measures: kind, name, legacy variables, then the default.

/// `title_bar.css` and its control tokens.
pub const TITLE_BAR: ControlSheet = ControlSheet {
    name: "title-bar",
    label: "Title bar",
    file: "title_bar.css",
    prefix: CAMBIUM_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        Length "title-bar-command-size" [] => "30px";
        Length "title-bar-command-font-size" [] => "17px";
        Length "title-bar-hint-font-size" [] => "13px";
        Length "title-bar-hint-padding" [] => "4px 7px";
        Color "title-bar-hint-background" [] => "var(--tabard-color-surface, #242a30)";
        Color "title-bar-hint-text" [] => "var(--tabard-color-text, #ffffff)";
        Length "title-bar-gap" ["--titlebar-gap"] => "10px";
        Length "title-bar-area-height" ["--titlebar-area-height"] => "0px";
        Length "title-bar-min-height" ["--titlebar-min-height"] => "var(--tabard-control-3, 36px)";
        Length "title-bar-area-x" ["--titlebar-area-x"] => "0px";
        Length "title-bar-padding" ["--titlebar-padding"] => "var(--tabard-space-5, 12px)";
        Length "title-bar-area-width" ["--titlebar-area-width"] => "100%";
        Length "title-bar-actions-gap" ["--titlebar-action-gap"] => "var(--tabard-space-4, 8px)";
        Length "title-bar-caption-min-height" [] => "30px";
        Length "title-bar-caption-padding" [] => "var(--tabard-space-2, 4px) var(--tabard-space-4, 8px)";
        Color "title-bar-caption-hover-background" ["--titlebar-control-hover"] => "var(--tabard-color-surface-2, transparent)";
    ],
};
