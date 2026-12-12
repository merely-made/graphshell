/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Control tokens: one named value for each thing a control paints or
//! measures, kept as data beside the stylesheet that reads it.
//!
//! A crate that owns stylesheets declares a [`ControlSheet`] per sheet: its
//! file, the prefix its tokens carry (`--cambium-`, `--turnstone-`), and its
//! [`ControlToken`]s. The sheet names tokens only. The crate's build script
//! calls [`build_sheets`], which refuses a sheet that breaks the rule
//! ([`check_control_stylesheet`]) and writes the expanded sheet
//! ([`expand_control_tokens`]) for the crate to include.
//!
//! A value is taken from the first layer that sets it: the token itself, set
//! by an app or a person on any ancestor ([`control_token_overrides`]); then
//! an older variable the token lists under [`ControlToken::legacy`]; then the
//! token's default, a theme value with the literal used when no theme
//! supplies it.
//!
//! This crate names nothing outside `std`, so it is cheap as a build
//! dependency.

use std::path::Path;

/// The theme's custom-property prefix. A sheet may not read it directly; a
/// token's default does.
pub const THEME_PREFIX: &str = "--tabard-";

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

/// What a control token's value is, so an editor can offer the right control.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ControlTokenKind {
    Color,
    Length,
    Number,
    FontFamily,
    /// A `box-shadow` value: offsets, blur and a colour.
    Shadow,
}

/// One thing a control paints or measures.
///
/// `name` is `<control>-<part>`, without the sheet's prefix. `default` is a
/// CSS value built from theme values, each with the literal used when no
/// theme supplies it. `legacy` lists the older variables that still set this
/// token, nearest first, so hosts written against them keep working.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlToken {
    pub name: &'static str,
    pub kind: ControlTokenKind,
    pub legacy: &'static [&'static str],
    pub default: &'static str,
}

impl ControlToken {
    /// The value used while the token is unset: each legacy variable in turn,
    /// then the theme default.
    pub fn unset_value(&self) -> String {
        let mut value = self.default.to_owned();
        for legacy in self.legacy.iter().rev() {
            value = format!("var({legacy}, {value})");
        }
        value
    }
}

/// One stylesheet and the tokens it reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlSheet {
    /// A short key, unique within its crate.
    pub name: &'static str,
    /// What a person sees as the group name.
    pub label: &'static str,
    /// The source file, relative to the crate's `src/`.
    pub file: &'static str,
    /// The custom-property prefix of its tokens, such as `--cambium-`.
    pub prefix: &'static str,
    /// Variable prefixes from before control tokens. The sheet may declare
    /// them (as aliases other sheets still read) and may not read them.
    pub legacy_prefixes: &'static [&'static str],
    /// Selectors whose corner radii draw a mark and are not design decisions.
    pub drawn_selectors: &'static [&'static str],
    /// Selectors whose padding, gap and minimum height the crate's own code
    /// computes layout with. A token there would let an override break that
    /// arithmetic, so those lengths stay raw.
    pub measured_selectors: &'static [&'static str],
    /// Its tokens, in stylesheet order.
    pub tokens: &'static [ControlToken],
}

impl ControlSheet {
    /// The token named `name`, with or without the sheet's prefix.
    pub fn token(&self, name: &str) -> Option<&'static ControlToken> {
        let name = name.strip_prefix(self.prefix).unwrap_or(name);
        self.tokens.iter().find(|token| token.name == name)
    }

    /// The custom property an app or a person sets for `token`.
    pub fn property(&self, token: &ControlToken) -> String {
        format!("{}{}", self.prefix, token.name)
    }

    /// The full reference a stylesheet resolves: the token, else its
    /// [`ControlToken::unset_value`].
    pub fn reference(&self, token: &ControlToken) -> String {
        format!("var({}, {})", self.property(token), token.unset_value())
    }

    fn reference_start(&self) -> String {
        format!("var({}", self.prefix)
    }
}

/// One [`ControlToken`] per line: kind, name, legacy variables, then the
/// theme default. A macro so a table stays one line per token.
#[macro_export]
macro_rules! control_tokens {
    ($($kind:ident $name:literal [$($legacy:literal),*] => $default:literal;)*) => {
        &[$($crate::ControlToken {
            name: $name,
            kind: $crate::ControlTokenKind::$kind,
            legacy: &[$($legacy),*],
            default: $default,
        }),*]
    };
}

fn is_token_name_byte(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
}

/// Each token reference in `value`: its name and whether it is a bare
/// `var(<prefix><name>)` with no fallback of its own.
fn token_references<'a>(value: &'a str, start: &str) -> Vec<(usize, usize, &'a str, bool)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = value[from..].find(start).map(|at| at + from) {
        let name_start = at + start.len();
        let name_len = value[name_start..]
            .bytes()
            .position(|byte| !is_token_name_byte(byte))
            .unwrap_or(value.len() - name_start);
        let name_end = name_start + name_len;
        let bare = value[name_end..].starts_with(')');
        let end = if bare { name_end + 1 } else { name_end };
        found.push((at, end, &value[name_start..name_end], bare));
        from = end;
    }
    found
}

/// Replace every `var(<prefix><name>)` in `css` with the token's full
/// reference. A token the sheet does not hold, or a reference that carries
/// its own fallback, is an error: defaults live in the table only.
///
/// # Errors
///
/// One message for each reference that is unknown or carries a fallback.
pub fn expand_control_tokens(css: &str, sheet: &ControlSheet) -> Result<String, Vec<String>> {
    let mut out = String::with_capacity(css.len() * 2);
    let mut errors = Vec::new();
    let mut copied = 0;
    for (at, end, name, bare) in token_references(css, &sheet.reference_start()) {
        out.push_str(&css[copied..at]);
        copied = end;
        let prefix = sheet.prefix;
        match sheet.token(name) {
            _ if !bare => {
                errors.push(format!(
                    "{prefix}{name}: a control stylesheet names the token alone; its default lives in the token table"
                ));
                out.push_str(&css[at..end]);
            }
            Some(token) => out.push_str(&sheet.reference(token)),
            None => {
                errors.push(format!("{prefix}{name} is not in the {} token table", sheet.name));
                out.push_str(&css[at..end]);
            }
        }
    }
    out.push_str(&css[copied..]);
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

fn has_raw_length(value: &str, start: &str) -> bool {
    let mut stripped = String::new();
    let mut copied = 0;
    for (at, end, _, bare) in token_references(value, start) {
        stripped.push_str(&value[copied..at]);
        stripped.push(' ');
        copied = if bare { end } else { at + start.len() };
    }
    stripped.push_str(&value[copied..]);
    let bytes = stripped.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let starts_number = bytes[index].is_ascii_digit()
            || (bytes[index] == b'.' && index + 1 < bytes.len() && bytes[index + 1].is_ascii_digit());
        if !starts_number {
            index += 1;
            continue;
        }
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
    }
    false
}

fn check_declarations(
    sheet: &ControlSheet,
    selector: &str,
    body: &str,
    used: &mut Vec<String>,
    errors: &mut Vec<String>,
) {
    let drawn = sheet.drawn_selectors.iter().any(|mark| selector.contains(mark));
    let measured = sheet.measured_selectors.iter().any(|mark| selector.contains(mark));
    let selector = selector.split_whitespace().collect::<Vec<_>>().join(" ");
    let start = sheet.reference_start();
    for declaration in body.split(';') {
        let Some((property, value)) = declaration.split_once(':') else {
            continue;
        };
        let (property, value) = (property.trim(), value.trim());
        used.extend(
            token_references(value, &start)
                .into_iter()
                .map(|(_, _, name, _)| name.to_owned()),
        );
        if property.starts_with("--") {
            if property.starts_with(sheet.prefix) {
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
        if value.contains(THEME_PREFIX) {
            errors.push(format!(
                "{selector}: {property} names a theme value ({value}); name a control token whose default is that theme value"
            ));
        }
        for prefix in sheet.legacy_prefixes {
            if value.contains(prefix) {
                errors.push(format!(
                    "{selector}: {property} reads the legacy variable family {prefix}* ({value})"
                ));
            }
        }
        let exempt = (drawn && property == "border-radius")
            || (measured && property != "border-radius" && property != "font-size");
        let sized = SIZED_PROPERTIES.contains(&property) && !exempt;
        if sized && has_raw_length(value, &start) {
            errors.push(format!("{selector}: {property} holds a raw length ({value})"));
        }
    }
}

fn check_block(sheet: &ControlSheet, css: &str, used: &mut Vec<String>, errors: &mut Vec<String>) {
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
            check_block(sheet, body, used, errors);
        } else {
            check_declarations(sheet, prelude, body, used, errors);
        }
        index = close;
    }
}

/// Check one control stylesheet against the rule that keeps tokens honest:
/// it holds no raw colour, no raw length in a sized property, no theme value
/// and no legacy variable read; every token it names is in the sheet's table,
/// and every token in the table is used.
///
/// # Errors
///
/// One message for each declaration or token that breaks the rule.
pub fn check_control_stylesheet(css: &str, sheet: &ControlSheet) -> Result<(), Vec<String>> {
    let css = strip_comments(css);
    let mut used = Vec::new();
    let mut errors = Vec::new();
    check_block(sheet, &css, &mut used, &mut errors);
    let prefix = sheet.prefix;
    for name in &used {
        if sheet.token(name).is_none() {
            errors.push(format!("{prefix}{name} is not in the {} token table", sheet.name));
        }
    }
    for (index, token) in sheet.tokens.iter().enumerate() {
        if !used.iter().any(|name| name == token.name) {
            errors.push(format!("{prefix}{} is in the table and unused", token.name));
        }
        if sheet.tokens[..index].iter().any(|earlier| earlier.name == token.name) {
            errors.push(format!("{prefix}{} is listed twice", token.name));
        }
    }
    errors.sort();
    errors.dedup();
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

/// A rule that sets control tokens for everything under `selector`: the
/// override layer. A name carries its sheet's prefix or not, and is looked up
/// in `sheets` in order. A name outside every table, or a value that could
/// end the declaration, is refused, so a stored override cannot inject other
/// rules.
///
/// # Errors
///
/// The first name that is not a control token, or the first value that is
/// not a single CSS value.
pub fn control_token_overrides<'a>(
    sheets: &[&ControlSheet],
    selector: &str,
    overrides: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<String, String> {
    let mut declarations = String::new();
    for (name, value) in overrides {
        let (sheet, token) = sheets
            .iter()
            .find_map(|sheet| sheet.token(name).map(|token| (sheet, token)))
            .ok_or_else(|| format!("{name} is not a control token"))?;
        let property = sheet.property(token);
        let value = value.trim();
        if value.is_empty() || value.contains([';', '{', '}', '<', '\\']) || value.contains("/*") {
            return Err(format!("{property}: {value:?} is not a single CSS value"));
        }
        declarations.push_str(&format!("  {property}: {value};\n"));
    }
    if declarations.is_empty() {
        return Ok(String::new());
    }
    Ok(format!("{selector} {{\n{declarations}}}\n"))
}

/// The build step for a crate that owns control stylesheets. For each sheet
/// it reads `<source>/<file>`, checks it, and writes the expanded sheet to
/// `<out>/<file>`. Call it from `build.rs` with `CARGO_MANIFEST_DIR/src` and
/// `OUT_DIR`, then `include_str!(concat!(env!("OUT_DIR"), "/<file>"))`.
///
/// # Panics
///
/// When a sheet cannot be read or written, or breaks the rule. The message
/// lists every finding.
pub fn build_sheets(source: &Path, out: &Path, sheets: &[&ControlSheet]) {
    let mut failures = Vec::new();
    for sheet in sheets {
        let path = source.join(sheet.file);
        println!("cargo:rerun-if-changed={}", path.display());
        let css = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        if let Err(errors) = check_control_stylesheet(&css, sheet) {
            failures.extend(errors.into_iter().map(|error| format!("{}: {error}", sheet.file)));
        }
        match expand_control_tokens(&css, sheet) {
            Ok(expanded) => {
                let target = out.join(sheet.file);
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent)
                        .unwrap_or_else(|error| panic!("create {}: {error}", parent.display()));
                }
                std::fs::write(&target, expanded)
                    .unwrap_or_else(|error| panic!("write {}: {error}", target.display()));
            }
            Err(errors) => {
                failures.extend(errors.into_iter().map(|error| format!("{}: {error}", sheet.file)));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "control stylesheets break the control-token rule:\n  {}",
        failures.join("\n  ")
    );
}

#[cfg(test)]
mod tests;
