// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! The person's own density, roundness and motion as appearance settings.
//!
//! Each row offers "Theme's own" plus the seed's steps. "Theme's own" clears
//! the person's seed, so the chosen theme's measure applies again.

use mere_surface_api::settings::{
    SettingControl, SettingMovement, SettingMutability, SettingOption, SettingScope,
    SettingSecurity, SettingSpec, SettingValue, SettingsError,
};
use tabard::{Density, MeasureChoice, Motion, Roundness};

pub const DENSITY_SETTING: &str = "measures.density";
pub const ROUNDNESS_SETTING: &str = "measures.roundness";
pub const MOTION_SETTING: &str = "measures.motion";

/// The option value that follows the theme.
pub const FOLLOW_THEME: &str = "theme";

fn row(id: &str, label: &str, steps: &[(&str, &str)], chosen: Option<&str>) -> SettingSpec {
    let mut options = vec![SettingOption {
        value: FOLLOW_THEME.into(),
        label: "Theme's own".into(),
    }];
    options.extend(steps.iter().map(|(value, label)| SettingOption {
        value: (*value).into(),
        label: (*label).into(),
    }));
    SettingSpec {
        id: id.into(),
        label: label.into(),
        scope: SettingScope::Application,
        movement: SettingMovement::LocalOnly,
        mutability: SettingMutability::Live,
        security: SettingSecurity::Ordinary,
        control: SettingControl::Choice { options },
        value: SettingValue::Text(chosen.unwrap_or(FOLLOW_THEME).into()),
    }
}

/// The three measure rows for `choice`.
pub fn measure_specs(choice: &MeasureChoice) -> Vec<SettingSpec> {
    let density = Density::ALL.map(|step| (step.key(), step.label()));
    let roundness = Roundness::ALL.map(|step| (step.key(), step.label()));
    let motion = Motion::ALL.map(|step| (step.key(), step.label()));
    vec![
        row(DENSITY_SETTING, "Density", &density, choice.density.map(Density::key)),
        row(ROUNDNESS_SETTING, "Corners", &roundness, choice.roundness.map(Roundness::key)),
        row(MOTION_SETTING, "Motion", &motion, choice.motion.map(Motion::key)),
    ]
}

fn pick<T: Copy>(
    setting_id: &str,
    value: &str,
    steps: &[T],
    key: fn(T) -> &'static str,
) -> Result<Option<T>, SettingsError> {
    if value == FOLLOW_THEME {
        return Ok(None);
    }
    steps
        .iter()
        .copied()
        .find(|step| key(*step) == value)
        .map(Some)
        .ok_or_else(|| SettingsError::InvalidValue {
            setting_id: setting_id.into(),
            message: format!(
                "expected one of {FOLLOW_THEME}, {}",
                steps.iter().map(|step| key(*step)).collect::<Vec<_>>().join(", ")
            ),
        })
}

/// Apply a write to one measure row. `None` when `setting_id` is not a
/// measure row, so the caller can try its other settings.
pub fn apply_measure(
    choice: &mut MeasureChoice,
    setting_id: &str,
    value: &SettingValue,
) -> Option<Result<(), SettingsError>> {
    if ![DENSITY_SETTING, ROUNDNESS_SETTING, MOTION_SETTING].contains(&setting_id) {
        return None;
    }
    let SettingValue::Text(value) = value else {
        return Some(Err(SettingsError::InvalidValue {
            setting_id: setting_id.into(),
            message: "expected Text".into(),
        }));
    };
    let value = value.trim();
    Some(match setting_id {
        DENSITY_SETTING => {
            pick(setting_id, value, &Density::ALL, Density::key).map(|step| choice.density = step)
        },
        ROUNDNESS_SETTING => pick(setting_id, value, &Roundness::ALL, Roundness::key)
            .map(|step| choice.roundness = step),
        _ => pick(setting_id, value, &Motion::ALL, Motion::key).map(|step| choice.motion = step),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_offer_the_theme_and_every_step_and_show_the_choice() {
        let mut choice = MeasureChoice::default();
        let specs = measure_specs(&choice);
        assert_eq!(specs.len(), 3);
        for spec in &specs {
            assert_eq!(spec.value, SettingValue::Text(FOLLOW_THEME.into()));
            let SettingControl::Choice { options } = &spec.control else {
                panic!("a measure row is a choice");
            };
            assert_eq!(options.len(), 4);
            assert_eq!(options[0].value, FOLLOW_THEME);
        }
        choice.density = Some(Density::Compact);
        assert_eq!(measure_specs(&choice)[0].value, SettingValue::Text("compact".into()));
    }

    #[test]
    fn a_write_sets_one_seed_and_the_theme_option_clears_it() {
        let mut choice = MeasureChoice::default();
        let text = |value: &str| SettingValue::Text(value.into());
        apply_measure(&mut choice, MOTION_SETTING, &text("none")).unwrap().unwrap();
        apply_measure(&mut choice, ROUNDNESS_SETTING, &text("round")).unwrap().unwrap();
        assert_eq!(choice.motion, Some(Motion::None));
        assert_eq!(choice.roundness, Some(Roundness::Round));
        assert_eq!(choice.density, None);
        apply_measure(&mut choice, MOTION_SETTING, &text(FOLLOW_THEME)).unwrap().unwrap();
        assert_eq!(choice.motion, None);
        assert!(apply_measure(&mut choice, "chrome.theme", &text("dark")).is_none());
        assert!(matches!(
            apply_measure(&mut choice, DENSITY_SETTING, &text("huge")),
            Some(Err(SettingsError::InvalidValue { .. }))
        ));
        assert!(matches!(
            apply_measure(&mut choice, DENSITY_SETTING, &SettingValue::Boolean(true)),
            Some(Err(SettingsError::InvalidValue { .. }))
        ));
    }
}
