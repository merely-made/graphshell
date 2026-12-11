// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control tokens of `highlight.css`, in stylesheet order: the code font,
// then one colour per syntax role. A view that sets `--syntax-<role>` itself
// still wins; unset, a role follows the theme's `--tabard-syntax-<role>`.

/// `highlight.css` and its control tokens.
pub const HIGHLIGHT: ControlSheet = ControlSheet {
    name: "highlight",
    label: "Syntax highlighting",
    file: "highlight.css",
    prefix: CAMBIUM_PREFIX,
    legacy_prefixes: &LEGACY_PREFIXES,
    drawn_selectors: &DRAWN_SELECTORS,
    measured_selectors: &MEASURED_SELECTORS,
    tokens: control_tokens! [
        FontFamily "syntax-font" [] => "var(--tabard-font-code, monospace)";
        Color "syntax-heading" ["--syntax-heading"] => "var(--tabard-syntax-heading, currentColor)";
        Color "syntax-emphasis" ["--syntax-emphasis"] => "var(--tabard-syntax-emphasis, currentColor)";
        Color "syntax-strong" ["--syntax-strong"] => "var(--tabard-syntax-strong, currentColor)";
        Color "syntax-link" ["--syntax-link"] => "var(--tabard-syntax-link, currentColor)";
        Color "syntax-quote" ["--syntax-quote"] => "var(--tabard-syntax-quote, currentColor)";
        Color "syntax-verbatim" ["--syntax-verbatim"] => "var(--tabard-syntax-verbatim, currentColor)";
        Color "syntax-keyword" ["--syntax-keyword"] => "var(--tabard-syntax-keyword, currentColor)";
        Color "syntax-type" ["--syntax-type"] => "var(--tabard-syntax-type, currentColor)";
        Color "syntax-function" ["--syntax-function"] => "var(--tabard-syntax-function, currentColor)";
        Color "syntax-string" ["--syntax-string"] => "var(--tabard-syntax-string, currentColor)";
        Color "syntax-number" ["--syntax-number"] => "var(--tabard-syntax-number, currentColor)";
        Color "syntax-comment" ["--syntax-comment"] => "var(--tabard-syntax-comment, currentColor)";
        Color "syntax-punctuation" ["--syntax-punctuation"] => "var(--tabard-syntax-punctuation, currentColor)";
        Color "syntax-url" ["--syntax-url"] => "var(--tabard-syntax-url, currentColor)";
        Color "syntax-mention" ["--syntax-mention"] => "var(--tabard-syntax-mention, currentColor)";
        Color "syntax-tag" ["--syntax-tag"] => "var(--tabard-syntax-tag, currentColor)";
    ],
};
