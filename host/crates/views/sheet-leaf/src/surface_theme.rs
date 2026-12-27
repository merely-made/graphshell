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

pub fn from_surface(theme: &SurfaceTheme) -> SheetTheme {
    SheetTheme {
        ink: colour(theme.text),
        accent: colour(theme.root),
        muted: colour(theme.guide),
    }
}

pub fn ground_of(theme: &SurfaceTheme) -> ColorF {
    ColorF {
        r: theme.ground[0],
        g: theme.ground[1],
        b: theme.ground[2],
        a: 1.0,
    }
}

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
