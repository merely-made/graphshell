// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control tokens of `command_menu_bar.css`, in stylesheet order. One line per thing the
// sheet paints or measures: kind, name, legacy variables, then the default.

/// `command_menu_bar.css` and its control tokens.
pub const COMMAND_MENU_BAR: ControlSheet = ControlSheet {
    name: "command-menu-bar",
    label: "Command menu bar",
    file: "command_menu_bar.css",
    prefix: CAMBIUM_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        Length "menu-bar-item-padding" [] => "var(--tabard-space-3, 5px) var(--tabard-space-5, 10px)";
        Length "menu-bar-menu-padding" [] => "var(--tabard-space-2, 4px)";
        Color "menu-bar-menu-background" ["--menu-background"] => "var(--tabard-color-surface, #242833)";
        Color "menu-bar-menu-text" ["--menu-foreground"] => "var(--tabard-color-text, #f5f5f5)";
        Shadow "menu-bar-menu-shadow" [] => "0 8px 24px #0006";
        Length "menu-bar-row-gap" [] => "var(--tabard-space-5, 12px)";
        Length "menu-bar-row-min-height" [] => "var(--tabard-control-2, 28px)";
        Length "menu-bar-row-padding" [] => "var(--tabard-space-1, 2px) var(--tabard-space-4, 8px)";
        Color "menu-bar-row-selected-background" ["--menu-selection"] => "var(--tabard-color-surface-2, #40546f)";
        Length "menu-bar-reason-font-size" [] => ".85em";
    ],
};
