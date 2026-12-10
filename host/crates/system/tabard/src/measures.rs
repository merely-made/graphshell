// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0

//! Theme measures: spacing, corner radius, control size and motion, derived
//! from three seeds the way Tinct derives a palette from colour seeds.
//!
//! A person picks a density, a roundness and a motion level. Each seed drives
//! one small scale, published as `--tabard-space-*`, `--tabard-radius-*`,
//! `--tabard-control-*` and `--tabard-motion-*`. Controls never read a step
//! by a pixel value; they name the step, so one seed moves every control.
//! Font sizes stay with [`Typography`](crate::Typography).

use serde::{Deserialize, Serialize};

/// How much room controls and their gaps take.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Density {
    Compact,
    #[default]
    Regular,
    Roomy,
}

/// How round corners are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Roundness {
    Square,
    #[default]
    Regular,
    Round,
}

/// How much controls animate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    #[default]
    Full,
    Reduced,
    None,
}

impl Density {
    pub const ALL: [Self; 3] = [Self::Compact, Self::Regular, Self::Roomy];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Regular => "regular",
            Self::Roomy => "roomy",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Regular => "Regular",
            Self::Roomy => "Roomy",
        }
    }
}

impl Roundness {
    pub const ALL: [Self; 3] = [Self::Square, Self::Regular, Self::Round];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Square => "square",
            Self::Regular => "regular",
            Self::Round => "round",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Square => "Square",
            Self::Regular => "Regular",
            Self::Round => "Round",
        }
    }
}

impl Motion {
    pub const ALL: [Self; 3] = [Self::Full, Self::Reduced, Self::None];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Reduced => "reduced",
            Self::None => "none",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Full => "Full",
            Self::Reduced => "Reduced",
            Self::None => "None",
        }
    }
}

/// Steps in the spacing scale (`--tabard-space-1` to `-7`).
pub const SPACE_STEPS: usize = 7;
/// Steps in the corner-radius scale (`--tabard-radius-1` to `-4`).
pub const RADIUS_STEPS: usize = 4;
/// Steps in the control-height scale (`--tabard-control-1` to `-3`).
pub const CONTROL_STEPS: usize = 3;
/// Steps in the motion scale (`--tabard-motion-1` and `-2`).
pub const MOTION_STEPS: usize = 2;

/// The measure seeds of a theme. Absent fields read as regular, so a theme
/// file written before measures existed is unchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measures {
    #[serde(default)]
    pub density: Density,
    #[serde(default)]
    pub roundness: Roundness,
    #[serde(default)]
    pub motion: Motion,
}

/// The measure seeds a person set for themselves. An unset seed follows the
/// theme, so a choice stores only what the person changed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MeasureChoice {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub density: Option<Density>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roundness: Option<Roundness>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<Motion>,
}

impl MeasureChoice {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The theme's measures with each seed this choice sets put over them.
    pub fn over(&self, theme: Measures) -> Measures {
        Measures {
            density: self.density.unwrap_or(theme.density),
            roundness: self.roundness.unwrap_or(theme.roundness),
            motion: self.motion.unwrap_or(theme.motion),
        }
    }
}

impl Measures {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Spacing steps in CSS pixels, smallest first.
    pub const fn space(&self) -> [u16; SPACE_STEPS] {
        match self.density {
            Density::Compact => [1, 2, 4, 6, 8, 12, 16],
            Density::Regular => [2, 4, 6, 8, 12, 16, 24],
            Density::Roomy => [3, 6, 8, 12, 16, 24, 32],
        }
    }

    /// Corner radii in CSS pixels, smallest first.
    pub const fn radius(&self) -> [u16; RADIUS_STEPS] {
        match self.roundness {
            Roundness::Square => [0, 0, 0, 0],
            Roundness::Regular => [2, 4, 6, 8],
            Roundness::Round => [4, 8, 12, 16],
        }
    }

    /// Control heights in CSS pixels: a small mark, a row, a bar.
    pub const fn control(&self) -> [u16; CONTROL_STEPS] {
        match self.density {
            Density::Compact => [18, 24, 30],
            Density::Regular => [20, 28, 36],
            Density::Roomy => [24, 34, 44],
        }
    }

    /// Durations in milliseconds: a quick response, a longer move.
    pub const fn motion_ms(&self) -> [u16; MOTION_STEPS] {
        match self.motion {
            Motion::Full => [120, 240],
            Motion::Reduced => [0, 80],
            Motion::None => [0, 0],
        }
    }

    /// Every measure as a custom-property name and value, in a fixed order.
    pub fn properties(&self) -> Vec<(String, String)> {
        let mut out = Vec::with_capacity(SPACE_STEPS + RADIUS_STEPS + CONTROL_STEPS + MOTION_STEPS);
        for (index, value) in self.space().into_iter().enumerate() {
            out.push((format!("--tabard-space-{}", index + 1), format!("{value}px")));
        }
        for (index, value) in self.radius().into_iter().enumerate() {
            out.push((format!("--tabard-radius-{}", index + 1), format!("{value}px")));
        }
        for (index, value) in self.control().into_iter().enumerate() {
            out.push((format!("--tabard-control-{}", index + 1), format!("{value}px")));
        }
        for (index, value) in self.motion_ms().into_iter().enumerate() {
            out.push((format!("--tabard-motion-{}", index + 1), format!("{value}ms")));
        }
        out
    }

    /// Custom-property declarations for an isolated specimen or host boundary.
    pub fn css_property_declarations(&self) -> String {
        let mut css = String::new();
        for (name, value) in self.properties() {
            css.push_str(&format!("  {name}: {value};\n"));
        }
        css
    }

    /// A deterministic `:root` stylesheet of every measure.
    pub fn css_custom_properties(&self) -> String {
        format!(":root {{\n{}}}\n", self.css_property_declarations())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_theme_file_reads_as_regular_measures() {
        let measures: Measures = serde_json::from_str("{}").unwrap();
        assert!(measures.is_default());
        assert_eq!(
            serde_json::to_string(&Measures {
                density: Density::Roomy,
                ..Measures::default()
            })
            .unwrap(),
            r#"{"density":"roomy","roundness":"regular","motion":"full"}"#
        );
    }

    #[test]
    fn a_choice_overrides_only_the_seeds_it_sets() {
        let theme = Measures {
            density: Density::Roomy,
            roundness: Roundness::Round,
            motion: Motion::Full,
        };
        assert_eq!(MeasureChoice::default().over(theme), theme);
        assert_eq!(serde_json::to_string(&MeasureChoice::default()).unwrap(), "{}");
        let choice: MeasureChoice = serde_json::from_str(r#"{"motion":"none"}"#).unwrap();
        assert_eq!(
            choice.over(theme),
            Measures {
                motion: Motion::None,
                ..theme
            }
        );
    }

    #[test]
    fn each_seed_moves_only_its_own_scales() {
        let regular = Measures::default();
        let compact = Measures {
            density: Density::Compact,
            ..regular
        };
        assert_ne!(compact.space(), regular.space());
        assert_ne!(compact.control(), regular.control());
        assert_eq!(compact.radius(), regular.radius());
        assert_eq!(compact.motion_ms(), regular.motion_ms());
        let square = Measures {
            roundness: Roundness::Square,
            ..regular
        };
        assert_eq!(square.radius(), [0; RADIUS_STEPS]);
        assert_eq!(square.space(), regular.space());
        let still = Measures {
            motion: Motion::None,
            ..regular
        };
        assert_eq!(still.motion_ms(), [0; MOTION_STEPS]);
    }

    #[test]
    fn scales_rise_and_densities_order() {
        for density in Density::ALL {
            let measures = Measures {
                density,
                ..Measures::default()
            };
            assert!(measures.space().windows(2).all(|pair| pair[0] < pair[1]));
            assert!(measures.control().windows(2).all(|pair| pair[0] < pair[1]));
        }
        let [compact, regular, roomy] = Density::ALL.map(|density| Measures {
            density,
            ..Measures::default()
        });
        for step in 0..SPACE_STEPS {
            assert!(compact.space()[step] < regular.space()[step]);
            assert!(regular.space()[step] < roomy.space()[step]);
        }
    }

    #[test]
    fn the_stylesheet_is_deterministic_and_complete() {
        let css = Measures::default().css_custom_properties();
        assert!(css.starts_with(":root {\n  --tabard-space-1: 2px;\n"));
        assert!(css.contains("  --tabard-radius-4: 8px;\n"));
        assert!(css.contains("  --tabard-control-2: 28px;\n"));
        assert!(css.ends_with("  --tabard-motion-2: 240ms;\n}\n"));
        assert_eq!(css.lines().count(), 2 + SPACE_STEPS + RADIUS_STEPS + CONTROL_STEPS + MOTION_STEPS);
    }
}
