// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// The control-token model. This file names nothing outside `std` because the
// build script includes it too: the script expands and checks the control
// stylesheets with the same code the crate publishes.

/// The prefix every control token carries as a CSS custom property.
pub const CONTROL_TOKEN_PREFIX: &str = "--cambium-";

/// Variable prefixes from before control tokens. A control stylesheet may
/// declare them (as aliases other sheets still read) and may not read them.
pub const LEGACY_PREFIXES: [&str; 4] = ["--shell-", "--workspace-", "--titlebar-", "--scope-field-"];

/// Selectors whose corner radii draw a mark and are not design decisions.
pub const DRAWN_SELECTORS: [&str; 7] = [
    ".shell-mark-",
    ".shell-icon-part",
    ".control-mark",
    ".scope-arrow",
    ".checkbox",
    ".toggle",
    ".radio-indicator",
];

/// Properties whose lengths must come from a control token.
pub const SIZED_PROPERTIES: [&str; 9] = [
    "font-size",
    "padding",
    "padding-top",
    "padding-right",
    "padding-bottom",
    "padding-left",
    "gap",
    "min-height",
    "border-radius",
];

/// The stylesheet a control token belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ControlSheet {
    Shell,
    TitleBar,
    Workspace,
}

impl ControlSheet {
    pub const ALL: [Self; 3] = [Self::Shell, Self::TitleBar, Self::Workspace];

    /// The source file under `src/`.
    pub const fn file(self) -> &'static str {
        match self {
            Self::Shell => "shell.css",
            Self::TitleBar => "title_bar.css",
            Self::Workspace => "instrument.css",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Shell => "Shell",
            Self::TitleBar => "Title bar",
            Self::Workspace => "Workspace",
        }
    }
}

/// What a control token's value is, so an editor can offer the right control.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ControlTokenKind {
    Color,
    Length,
    Number,
    FontFamily,
}

/// One thing a control paints or measures.
///
/// `name` is `<control>-<part>`. `default` is a CSS value built from theme
/// values (`--tabard-*`), each with the literal used when no theme supplies
/// it. `legacy` lists the older variables that still set this token, nearest
/// first, so hosts written against them keep working.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlToken {
    pub name: &'static str,
    pub sheet: ControlSheet,
    pub kind: ControlTokenKind,
    pub legacy: &'static [&'static str],
    pub default: &'static str,
}

impl ControlToken {
    /// The custom property an app or a person sets: `--cambium-<name>`.
    pub fn property(&self) -> String {
        format!("{CONTROL_TOKEN_PREFIX}{}", self.name)
    }

    /// The value used while the token is unset: each legacy variable in turn,
    /// then the theme default.
    pub fn unset_value(&self) -> String {
        let mut value = self.default.to_owned();
        for legacy in self.legacy.iter().rev() {
            value = format!("var({legacy}, {value})");
        }
        value
    }

    /// The full reference a stylesheet resolves: the token, else
    /// [`Self::unset_value`].
    pub fn reference(&self) -> String {
        format!("var({}, {})", self.property(), self.unset_value())
    }
}

/// One [`ControlToken`] per line: sheet, kind, name, legacy variables, then
/// the theme default. A macro so the table stays one line per token.
macro_rules! control_tokens {
    ($($sheet:ident $kind:ident $name:literal [$($legacy:literal),*] => $default:literal;)*) => {
        &[$(ControlToken {
            name: $name,
            sheet: ControlSheet::$sheet,
            kind: ControlTokenKind::$kind,
            legacy: &[$($legacy),*],
            default: $default,
        }),*]
    };
}

fn find_token<'a>(tokens: &'a [ControlToken], name: &str) -> Option<&'a ControlToken> {
    tokens.iter().find(|token| token.name == name)
}

fn is_token_name_byte(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
}

/// Replace every `var(--cambium-<name>)` in `css` with the token's full
/// reference. A token the table does not hold, or a reference that carries
/// its own fallback, is an error: defaults live in the table only.
///
/// # Errors
///
/// One message for each reference that is unknown or carries a fallback.
pub fn expand_control_tokens(css: &str, tokens: &[ControlToken]) -> Result<String, Vec<String>> {
    let needle = "var(--cambium-";
    let mut out = String::with_capacity(css.len() * 2);
    let mut errors = Vec::new();
    let mut rest = css;
    while let Some(at) = rest.find(needle) {
        out.push_str(&rest[..at]);
        let after = &rest[at + needle.len()..];
        let end = after
            .bytes()
            .position(|byte| !is_token_name_byte(byte))
            .unwrap_or(after.len());
        let name = &after[..end];
        if !after[end..].starts_with(')') {
            errors.push(format!(
                "--cambium-{name}: a control stylesheet names the token alone; its default lives in the token table"
            ));
            out.push_str(needle);
            rest = after;
            continue;
        }
        match find_token(tokens, name) {
            Some(token) => out.push_str(&token.reference()),
            None => {
                errors.push(format!("--cambium-{name} is not in the control token table"));
                out.push_str(needle);
                out.push_str(name);
                out.push(')');
            }
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    if errors.is_empty() { Ok(out) } else { Err(errors) }
}

fn strip_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start..].find("*/") {
            Some(end) => rest = &rest[start + end + 2..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

fn has_raw_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    for (index, byte) in bytes.iter().enumerate() {
        if *byte == b'#' {
            let digits = bytes[index + 1..]
                .iter()
                .take_while(|byte| byte.is_ascii_hexdigit())
                .count();
            if matches!(digits, 3 | 4 | 6 | 8) {
                return true;
            }
        }
    }
    ["rgb(", "rgba(", "hsl(", "hsla(", "oklch(", "oklab(", "color("]
        .iter()
        .any(|function| {
            value.match_indices(function).any(|(at, _)| {
                at == 0 || !(bytes[at - 1].is_ascii_alphanumeric() || bytes[at - 1] == b'-')
            })
        })
}

fn without_token_references(value: &str) -> String {
    let needle = "var(--cambium-";
    let mut out = String::new();
    let mut rest = value;
    while let Some(at) = rest.find(needle) {
        out.push_str(&rest[..at]);
        let after = &rest[at + needle.len()..];
        let end = after
            .bytes()
            .position(|byte| !is_token_name_byte(byte))
            .unwrap_or(after.len());
        rest = after[end..].strip_prefix(')').unwrap_or(&after[end..]);
        out.push(' ');
    }
    out.push_str(rest);
    out
}

fn has_raw_length(value: &str) -> bool {
    let stripped = without_token_references(value);
    let bytes = stripped.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index].is_ascii_digit() || (bytes[index] == b'.' && index + 1 < bytes.len() && bytes[index + 1].is_ascii_digit()) {
            let start = index;
            while index < bytes.len() && (bytes[index].is_ascii_digit() || bytes[index] == b'.') {
                index += 1;
            }
            let unit_start = index;
            while index < bytes.len() && bytes[index].is_ascii_alphabetic() {
                index += 1;
            }
            let number: f64 = stripped[start..unit_start].parse().unwrap_or(0.0);
            let unit = &stripped[unit_start..index];
            if number != 0.0 && matches!(unit, "px" | "em" | "rem" | "pt" | "ch" | "vh" | "vw") {
                return true;
            }
        } else {
            index += 1;
        }
    }
    false
}

fn check_declarations(selector: &str, body: &str, used: &mut Vec<String>, errors: &mut Vec<String>) {
    let drawn = DRAWN_SELECTORS.iter().any(|mark| selector.contains(mark));
    let selector = selector.split_whitespace().collect::<Vec<_>>().join(" ");
    for declaration in body.split(';') {
        let Some((property, value)) = declaration.split_once(':') else {
            continue;
        };
        let (property, value) = (property.trim(), value.trim());
        let mut rest = value;
        while let Some(at) = rest.find("var(--cambium-") {
            let after = &rest[at + "var(--cambium-".len()..];
            let end = after
                .bytes()
                .position(|byte| !is_token_name_byte(byte))
                .unwrap_or(after.len());
            used.push(after[..end].to_owned());
            rest = &after[end..];
        }
        if property.starts_with("--") {
            if property.starts_with(CONTROL_TOKEN_PREFIX) {
                errors.push(format!(
                    "{selector}: sets {property}; a control never sets a control token, an app or a person does"
                ));
            }
            // A legacy declaration is an alias other sheets still read.
            continue;
        }
        if has_raw_color(value) {
            errors.push(format!("{selector}: {property} holds a raw colour ({value})"));
        }
        if value.contains("--tabard-") {
            errors.push(format!(
                "{selector}: {property} names a theme value ({value}); name a control token whose default is that theme value"
            ));
        }
        for prefix in LEGACY_PREFIXES {
            if value.contains(prefix) {
                errors.push(format!(
                    "{selector}: {property} reads the legacy variable family {prefix}* ({value})"
                ));
            }
        }
        let sized = SIZED_PROPERTIES.contains(&property) && !(drawn && property == "border-radius");
        if sized && has_raw_length(value) {
            errors.push(format!("{selector}: {property} holds a raw length ({value})"));
        }
    }
}

fn check_block(css: &str, used: &mut Vec<String>, errors: &mut Vec<String>) {
    let bytes = css.as_bytes();
    let mut index = 0;
    while let Some(open) = css[index..].find('{').map(|at| at + index) {
        let prelude = css[index..open].trim();
        let mut depth = 1;
        let mut close = open + 1;
        while close < bytes.len() && depth > 0 {
            match bytes[close] {
                b'{' => depth += 1,
                b'}' => depth -= 1,
                _ => {}
            }
            close += 1;
        }
        let body = &css[open + 1..close.saturating_sub(1).max(open + 1)];
        if prelude.starts_with('@') {
            check_block(body, used, errors);
        } else {
            check_declarations(prelude, body, used, errors);
        }
        index = close;
    }
}

/// Check one control stylesheet against the rule that keeps tokens honest:
/// it holds no raw colour, no raw length in a sized property, no theme value
/// and no legacy variable read; every token it names is in the table, and
/// every token the table lists for `sheet` is used.
///
/// # Errors
///
/// One message for each declaration or token that breaks the rule.
pub fn check_control_stylesheet(
    css: &str,
    sheet: ControlSheet,
    tokens: &[ControlToken],
) -> Result<(), Vec<String>> {
    let css = strip_comments(css);
    let mut used = Vec::new();
    let mut errors = Vec::new();
    check_block(&css, &mut used, &mut errors);
    for name in &used {
        match find_token(tokens, name) {
            None => errors.push(format!("--cambium-{name} is not in the control token table")),
            Some(token) if token.sheet != sheet => errors.push(format!(
                "--cambium-{name} belongs to the {} sheet",
                token.sheet.label()
            )),
            Some(_) => {}
        }
    }
    for token in tokens.iter().filter(|token| token.sheet == sheet) {
        if !used.iter().any(|name| name == token.name) {
            errors.push(format!("--cambium-{} is in the table and unused", token.name));
        }
    }
    errors.sort();
    errors.dedup();
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}
