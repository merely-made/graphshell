// Copyright 2026 Mark Alan Boykin
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
// SPDX-License-Identifier: MPL-2.0
//! The one mapping from a surface theme to the sheet painter's roles.
//!
//! `sheet-leaf` paints a guest's vector sheet in three roles and names no theme; every pane
//! that paints one (the block pane, the Mod viewer) takes its colours from here, so a web page
//! and a native window read one mapping (mod projects D50).

use cartography::canvas::backdrop_surface::SurfaceTheme;

use crate::{ColorF, SheetTheme};

fn colour(c: [f32; 4]) -> ColorF {
    ColorF {
        r: c[0],
        g: c[1],
        b: c[2],
        a: c[3],
    }
}

/// The roles from a surface theme. Ink is the theme's text, accent its root colour and muted
/// its guide colour.
pub fn from_surface(theme: &SurfaceTheme) -> SheetTheme {
    SheetTheme {
        ink: colour(theme.text),
        accent: colour(theme.root),
        muted: colour(theme.guide),
    }
}

/// The pane background of a surface theme, which text runs must read against.
pub fn ground_of(theme: &SurfaceTheme) -> ColorF {
    ColorF {
        r: theme.ground[0],
        g: theme.ground[1],
        b: theme.ground[2],
        a: 1.0,
    }
}

/// The surface theme a derived palette gives (the web page's `backdrop_theme` reads the same
/// roles): ground is the background, text the body text, root the secondary
/// colour, guide the dim text at 0.35 alpha.
pub fn surface_of(palette: &tabard::ModePalette) -> SurfaceTheme {
    macro_rules! c {
        ($s:expr) => {
            [
                $s.r as f32 / 255.0,
                $s.g as f32 / 255.0,
                $s.b as f32 / 255.0,
                1.0,
            ]
        };
    }
    let p = &palette.palette;
    let mut guide = c!(p.text_dim);
    guide[3] *= 0.35;
    let ground = c!(p.bg);
    SurfaceTheme {
        ground,
        text: c!(p.text),
        guide,
        category: c!(p.primary),
        root: c!(p.secondary),
        fifth: c!(p.tertiary),
        warning: c!(p.danger),
    }
}
