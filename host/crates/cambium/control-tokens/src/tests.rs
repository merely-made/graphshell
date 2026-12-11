/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use super::*;

const SHEET: ControlSheet = ControlSheet {
    name: "card",
    label: "Card",
    file: "card.css",
    prefix: "--demo-",
    legacy_prefixes: &["--old-"],
    drawn_selectors: &[".card-mark"],
    measured_selectors: &[".card-measured"],
    tokens: control_tokens![
        Color "card-background" ["--old-surface"] => "var(--tabard-color-surface, #17232b)";
        Length "card-padding" [] => "var(--tabard-space-2, 3px) var(--tabard-space-3, 6px)";
        Length "card-min-height" ["--old-row", "--old-size"] => "var(--tabard-control-2, 28px)";
    ],
};

const CSS: &str = ".card { background:var(--demo-card-background); padding:var(--demo-card-padding); min-height:var(--demo-card-min-height); }";

#[test]
fn a_reference_prefers_the_token_then_legacy_then_the_theme() {
    let token = SHEET.token("card-min-height").unwrap();
    assert_eq!(SHEET.property(token), "--demo-card-min-height");
    assert_eq!(
        SHEET.reference(token),
        "var(--demo-card-min-height, var(--old-row, var(--old-size, var(--tabard-control-2, 28px))))"
    );
    assert_eq!(SHEET.token("--demo-card-background").unwrap().kind, ControlTokenKind::Color);
    assert!(SHEET.token("card-nope").is_none());
}

#[test]
fn a_clean_sheet_passes_and_expands() {
    assert_eq!(check_control_stylesheet(CSS, &SHEET), Ok(()));
    let expanded = expand_control_tokens(CSS, &SHEET).unwrap();
    for token in SHEET.tokens {
        assert!(expanded.contains(&SHEET.reference(token)), "{}", token.name);
    }
    assert!(expanded.starts_with(".card { background:var(--demo-card-background, var(--old-surface, var(--tabard-color-surface, #17232b)));"));
}

#[test]
fn the_rule_refuses_what_it_names() {
    for (extra, needle) in [
        (".x { color:#17232b; }", "raw colour"),
        (".x { background:rgba(1, 2, 3, .5); }", "raw colour"),
        (".x { padding:3px 6px; }", "raw length"),
        (".x { font-size:var(--tabard-font-label-size); }", "theme value"),
        (".x { color:var(--old-ink); }", "legacy variable"),
        (".x { gap:var(--demo-not-a-token); }", "not in the card token table"),
        (".x { --demo-card-padding:2px; }", "never sets a control token"),
        ("@media (pointer: coarse) { .x { min-height:44px; } }", "raw length"),
        (".x { border-radius:var(--demo-card-padding, 2px); }", "raw length"),
    ] {
        let errors = check_control_stylesheet(&format!("{CSS} {extra}"), &SHEET).unwrap_err();
        assert!(errors.iter().any(|error| error.contains(needle)), "{extra}: {errors:#?}");
    }
    let unused = check_control_stylesheet(".card { padding:var(--demo-card-padding); }", &SHEET).unwrap_err();
    assert_eq!(unused.len(), 2, "{unused:#?}");
    assert!(unused.iter().all(|error| error.contains("unused")));
    assert!(expand_control_tokens(".x { gap:var(--demo-card-padding, 2px); }", &SHEET).is_err());
    assert!(expand_control_tokens(".x { gap:var(--demo-nope); }", &SHEET).is_err());
}

#[test]
fn drawn_marks_legacy_aliases_and_unsized_properties_are_allowed() {
    let allowed = format!(
        "{CSS} /* #fff in a comment */ .card-mark {{ border-radius:2px; width:8px; }} \
         .x {{ --old-ink: var(--tabard-color-text); padding:0; margin:4px; color:currentColor; }}"
    );
    assert_eq!(check_control_stylesheet(&allowed, &SHEET), Ok(()));
}

#[test]
fn measured_selectors_keep_raw_spacing_but_not_raw_type_or_corners() {
    let measured = format!("{CSS} .card-measured {{ padding:8px; gap:4px; min-height:30px; }}");
    assert_eq!(check_control_stylesheet(&measured, &SHEET), Ok(()));
    for property in ["font-size:12px", "border-radius:4px"] {
        let refused = format!("{CSS} .card-measured {{ {property}; }}");
        assert!(check_control_stylesheet(&refused, &SHEET).is_err(), "{property}");
    }
}

#[test]
fn overrides_name_table_tokens_and_hold_one_value() {
    let sheets = [&SHEET];
    let css = control_token_overrides(
        &sheets,
        ":root",
        [("card-padding", "0"), ("--demo-card-min-height", " 44px ")],
    )
    .unwrap();
    assert_eq!(css, ":root {\n  --demo-card-padding: 0;\n  --demo-card-min-height: 44px;\n}\n");
    assert_eq!(control_token_overrides(&sheets, ":root", []), Ok(String::new()));
    assert!(control_token_overrides(&sheets, ":root", [("card-nope", "1px")]).is_err());
    assert!(control_token_overrides(&sheets, ":root", [("card-padding", "0; color:red")]).is_err());
    assert!(control_token_overrides(&sheets, ":root", [("card-padding", "0 } body { x")]).is_err());
}

#[test]
fn the_build_step_writes_the_expanded_sheet() {
    let root = std::env::temp_dir().join(format!("control-tokens-test-{}", std::process::id()));
    let (source, out) = (root.join("src"), root.join("out"));
    std::fs::create_dir_all(&source).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(source.join("card.css"), CSS).unwrap();
    build_sheets(&source, &out, &[&SHEET]);
    assert_eq!(
        std::fs::read_to_string(out.join("card.css")).unwrap(),
        expand_control_tokens(CSS, &SHEET).unwrap()
    );
    std::fs::remove_dir_all(&root).unwrap();
}
