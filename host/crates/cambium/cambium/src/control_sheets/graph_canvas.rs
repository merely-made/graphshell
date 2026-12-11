// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control tokens of `graph_canvas.css`, in stylesheet order. One line per thing the
// sheet paints or measures: kind, name, legacy variables, then the default.

/// `graph_canvas.css` and its control tokens.
pub const GRAPH_CANVAS: ControlSheet = ControlSheet {
    name: "graph-canvas",
    label: "Graph canvas swatch",
    file: "graph_canvas.css",
    prefix: CAMBIUM_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        Color "graph-swatch-background" [] => "rgba(127, 127, 127, 0.06)";
        Color "graph-swatch-border" [] => "rgba(127, 127, 127, 0.28)";
        Length "graph-swatch-radius" [] => "var(--tabard-radius-4, 7px)";
        Length "graph-swatch-node-radius" [] => "999px";
        Length "graph-swatch-label-font-size" [] => "var(--tabard-font-label-size, 10px)";
        Color "graph-swatch-expand-background" [] => "rgba(127, 127, 127, 0.10)";
        Length "graph-swatch-expand-radius" [] => "var(--tabard-radius-2, 4px)";
        Length "graph-swatch-expand-font-size" [] => "var(--tabard-font-label-size, 10px)";
        Length "graph-swatch-expand-padding" [] => "var(--tabard-space-1, 2px) var(--tabard-space-3, 5px)";
    ],
};
