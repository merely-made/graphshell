// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

use tabard::theme::choice::ThemeChoice;
use tabard::theme::registry::{Mode, THEME_ID_DEFAULT, ThemeRegistry};
use tabard::{Density, Measures, Motion, Theme, ThemePresentation, resolve_theme_choice};

fn roomy_theme() -> Theme {
    let registry = ThemeRegistry::default();
    let mut theme = Theme::new(
        "theme:roomy",
        "Roomy",
        registry.theme_def(THEME_ID_DEFAULT).unwrap().seeds,
    );
    theme.measures.density = Density::Roomy;
    theme
}

#[test]
fn a_theme_file_without_measures_reads_as_regular_and_writes_none() {
    let registry = ThemeRegistry::default();
    let stock = registry.theme_def(THEME_ID_DEFAULT).unwrap();
    assert!(stock.measures.is_default());
    let json = serde_json::to_string(stock).unwrap();
    assert!(!json.contains("measures"));
    let back: Theme = serde_json::from_str(&json).unwrap();
    assert_eq!(&back, stock);

    let roomy = roomy_theme();
    let json = serde_json::to_string(&roomy).unwrap();
    assert!(json.contains(r#""measures":{"density":"roomy""#));
    assert_eq!(serde_json::from_str::<Theme>(&json).unwrap(), roomy);
}

#[test]
fn every_theme_stylesheet_publishes_the_measures() {
    let roomy = roomy_theme();
    assert!(roomy.css_custom_properties().contains("--tabard-control-2: 34px;"));
    let css = roomy.css_custom_properties_for_mode(&Mode::Light).unwrap();
    assert!(css.contains("--tabard-space-4: 12px;"));
    assert!(css.contains("--tabard-color-bg"));
}

#[test]
fn a_choice_sets_seeds_over_the_theme_and_persists_only_what_it_sets() {
    let mut registry = ThemeRegistry::default();
    registry.add_user_theme(roomy_theme()).unwrap();
    let mut choice = ThemeChoice::new("theme:roomy", Some(Mode::Dark));
    assert!(!serde_json::to_string(&choice).unwrap().contains("measures"));

    let plain = resolve_theme_choice(&registry, &choice).unwrap();
    assert_eq!(plain.measures.density, Density::Roomy);

    choice.measures.density = Some(Density::Compact);
    choice.measures.motion = Some(Motion::None);
    let json = serde_json::to_string(&choice).unwrap();
    assert!(json.contains(r#""measures":{"density":"compact","motion":"none"}"#));
    assert_eq!(ThemeChoice::parse(&json).unwrap(), choice);

    let resolved = resolve_theme_choice(&registry, &choice).unwrap();
    assert_eq!(
        resolved.measures,
        Measures {
            density: Density::Compact,
            motion: Motion::None,
            ..Measures::default()
        }
    );
    assert_eq!(resolved.resolved.measures, choice.measures);
    assert_eq!(resolved.theme.measures.density, Density::Roomy);
    let ThemePresentation::Derived(palette) = resolved.presentation else {
        panic!("a canonical mode derives");
    };
    let css = palette.css_custom_properties();
    assert!(css.contains("--tabard-control-2: 24px;"));
    assert!(css.contains("--tabard-motion-2: 0ms;"));
}

#[test]
fn an_authored_stylesheet_gets_changed_measures_ahead_of_its_rules() {
    let mut theme = roomy_theme();
    let rule = ":root{--tabard-color-bg:#123456}".to_string();
    theme.mode_sheets.insert(Mode::Dark.as_key(), vec![rule.clone()]);
    let ThemePresentation::AuthoredStylesheet(sheets) = theme.presentation_for_mode(&Mode::Dark).unwrap() else {
        panic!("an attached sheet is authoritative");
    };
    assert_eq!(sheets.len(), 2);
    assert!(sheets[0].contains("--tabard-control-2: 34px;"));
    assert_eq!(sheets[1], rule);

    theme.measures = Measures::default();
    let ThemePresentation::AuthoredStylesheet(sheets) = theme.presentation_for_mode(&Mode::Dark).unwrap() else {
        panic!("an attached sheet is authoritative");
    };
    assert_eq!(sheets, vec![rule]);
}
