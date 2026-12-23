use crate::canvas::Canvas;
use crate::canvas::palette::{DerivedFacePalette, ThemeColor};
use tincture::{GatedRoles, Palette};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasRoles {
    pub ground: ThemeColor,
    pub edge: ThemeColor,
    pub text: ThemeColor,
    pub primary: ThemeColor,
    pub secondary: ThemeColor,
    pub tertiary: ThemeColor,
    pub success: ThemeColor,
    pub danger: ThemeColor,
    pub categories: [ThemeColor; 5],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasTheme {
    ground: [f32; 4],
    edge: [f32; 4],
    caption: [u8; 3],
    faces: DerivedFacePalette,
    categories: [[u8; 3]; 5],
}

fn unit(color: ThemeColor) -> [f32; 4] {
    color.to_array().map(|channel| f32::from(channel) / 255.0)
}

impl CanvasTheme {
    pub fn from_roles(roles: &CanvasRoles) -> Self {
        Self {
            ground: unit(roles.ground),
            edge: unit(roles.edge),
            caption: [roles.text.r, roles.text.g, roles.text.b],
            faces: DerivedFacePalette::from_roles(
                [roles.primary, roles.secondary, roles.tertiary],
                [roles.success, roles.danger],
                roles.text,
            ),
            categories: roles.categories.map(|color| [color.r, color.g, color.b]),
        }
    }

    pub fn from_palette(palette: &Palette, gated: &GatedRoles) -> Self {
        Self::from_roles(&CanvasRoles {
            ground: palette.bg,
            edge: palette.text_dim,
            text: palette.text,
            primary: palette.primary,
            secondary: palette.secondary,
            tertiary: palette.tertiary,
            success: gated.success,
            danger: gated.danger,
            categories: gated.category,
        })
    }

    pub fn ground(&self) -> [f32; 4] {
        self.ground
    }
}

impl Canvas {
    pub fn apply_theme(&mut self, theme: &CanvasTheme) {
        self.set_palette(theme.ground, theme.edge);
        self.set_caption_color(Some(theme.caption));
        self.set_derived_face_palette(theme.faces);
        self.set_category_colors(theme.categories);
    }

    pub fn set_caption_color(&mut self, color: Option<[u8; 3]>) {
        self.stage_style = crate::canvas::build::stage_style(color);
        self.caption_color = color;
    }

    pub(crate) fn caption_ink(&self) -> [u8; 3] {
        self.caption_color.unwrap_or(super::palette::CAPTION_FG)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color(value: u8) -> ThemeColor {
        ThemeColor::rgba(value, value / 2, 255 - value, 255)
    }

    #[test]
    fn roles_reach_the_face_palette_and_categories() {
        let roles = CanvasRoles {
            ground: color(10),
            edge: color(20),
            text: color(30),
            primary: color(40),
            secondary: color(50),
            tertiary: color(60),
            success: color(70),
            danger: color(80),
            categories: [color(90), color(100), color(110), color(120), color(130)],
        };
        let theme = CanvasTheme::from_roles(&roles);
        let faces = theme.faces.colors();
        assert_eq!(faces[0], color(40).to_array());
        assert_eq!(faces[3], color(70).to_array());
        assert_eq!(faces[4], color(80).to_array());
        assert_eq!(theme.categories[4], [130, 65, 125]);
        assert_eq!(theme.caption, [30, 15, 225]);
        assert_eq!(theme.ground(), unit(color(10)));
    }
}
