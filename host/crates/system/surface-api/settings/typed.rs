/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Typed colour and length values for settings rows.
//!
//! Both have one text form each, so a renderer can offer a plain text field
//! and a provider can store the text. The forms are the CSS ones: `#rrggbb`
//! or `#rrggbbaa` for a colour, a number followed by a unit for a length.

use std::fmt;

/// An sRGB colour with eight bits per channel and straight alpha.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SettingColor {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
}

impl SettingColor {
    /// An opaque colour.
    #[must_use]
    pub const fn opaque(red: u8, green: u8, blue: u8) -> Self {
        Self {
            red,
            green,
            blue,
            alpha: 0xff,
        }
    }

    /// Reads `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`. Surrounding
    /// whitespace is ignored; anything else is `None`.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let digits = text.trim().strip_prefix('#')?;
        if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let nibble = |index: usize| u8::from_str_radix(&digits[index..=index], 16).ok();
        let short = |index: usize| nibble(index).map(|value| value * 17);
        let long = |index: usize| u8::from_str_radix(&digits[index..index + 2], 16).ok();
        match digits.len() {
            3 => Some(Self::opaque(short(0)?, short(1)?, short(2)?)),
            4 => Some(Self {
                red: short(0)?,
                green: short(1)?,
                blue: short(2)?,
                alpha: short(3)?,
            }),
            6 => Some(Self::opaque(long(0)?, long(2)?, long(4)?)),
            8 => Some(Self {
                red: long(0)?,
                green: long(2)?,
                blue: long(4)?,
                alpha: long(6)?,
            }),
            _ => None,
        }
    }
}

/// Writes `#rrggbb`, or `#rrggbbaa` when the colour is not opaque.
impl fmt::Display for SettingColor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.red, self.green, self.blue)?;
        if self.alpha != 0xff {
            write!(f, "{:02x}", self.alpha)?;
        }
        Ok(())
    }
}

/// The units a length setting may carry.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum SettingLengthUnit {
    Px,
    Rem,
    Em,
    Percent,
}

impl SettingLengthUnit {
    /// Every unit, in the order a renderer should list them.
    pub const ALL: [Self; 4] = [Self::Px, Self::Rem, Self::Em, Self::Percent];

    /// The CSS suffix.
    #[must_use]
    pub const fn suffix(self) -> &'static str {
        match self {
            Self::Px => "px",
            Self::Rem => "rem",
            Self::Em => "em",
            Self::Percent => "%",
        }
    }
}

/// A finite number with a unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SettingLength {
    pub value: f64,
    pub unit: SettingLengthUnit,
}

impl SettingLength {
    /// Reads a number followed by a unit, such as `12px` or `0.5rem`. A bare
    /// number takes `default_unit`. A value that is not finite is `None`.
    #[must_use]
    pub fn parse(text: &str, default_unit: SettingLengthUnit) -> Option<Self> {
        let text = text.trim();
        // `rem` before `em`: the longer suffix has to be tried first.
        let units = [
            SettingLengthUnit::Px,
            SettingLengthUnit::Rem,
            SettingLengthUnit::Em,
            SettingLengthUnit::Percent,
        ];
        let (number, unit) = units
            .iter()
            .find_map(|unit| {
                text.strip_suffix(unit.suffix())
                    .map(|number| (number, *unit))
            })
            .unwrap_or((text, default_unit));
        let value: f64 = number.trim().parse().ok()?;
        value.is_finite().then_some(Self { value, unit })
    }
}

impl fmt::Display for SettingLength {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.value, self.unit.suffix())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_reads_every_hex_form_and_writes_the_shortest_long_one() {
        assert_eq!(
            SettingColor::parse("#1a2"),
            Some(SettingColor::opaque(0x11, 0xaa, 0x22))
        );
        assert_eq!(
            SettingColor::parse(" #17232B "),
            Some(SettingColor::opaque(0x17, 0x23, 0x2b))
        );
        let clear = SettingColor::parse("#17232b80").unwrap();
        assert_eq!(clear.alpha, 0x80);
        assert_eq!(clear.to_string(), "#17232b80");
        assert_eq!(SettingColor::opaque(1, 2, 3).to_string(), "#010203");
        for refused in ["", "17232b", "#12", "#12345", "#gggggg", "red", "#ééé"] {
            assert_eq!(SettingColor::parse(refused), None, "{refused}");
        }
    }

    #[test]
    fn a_length_reads_its_unit_and_survives_its_own_text() {
        let px = SettingLengthUnit::Px;
        assert_eq!(
            SettingLength::parse("0.5rem", px),
            Some(SettingLength {
                value: 0.5,
                unit: SettingLengthUnit::Rem
            })
        );
        assert_eq!(
            SettingLength::parse("2em", px).map(|length| length.unit),
            Some(SettingLengthUnit::Em)
        );
        assert_eq!(
            SettingLength::parse(" 12 ", px),
            Some(SettingLength {
                value: 12.0,
                unit: px
            })
        );
        for unit in SettingLengthUnit::ALL {
            let length = SettingLength { value: -1.25, unit };
            assert_eq!(SettingLength::parse(&length.to_string(), px), Some(length));
        }
        for refused in ["", "px", "12pt", "NaNpx", "infpx", "1e999px"] {
            assert_eq!(SettingLength::parse(refused, px), None, "{refused}");
        }
    }
}
