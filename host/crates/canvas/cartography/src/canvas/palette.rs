use crate::canvas::types::NodeState;
use tincture::{Palette, derive_palette, mix};
pub use tincture::{Seeds as ThemeSeeds, Srgb as ThemeColor};

pub const DERIVED_FACE_COLOR_COUNT: usize = 8;
const _: () = assert!(DERIVED_FACE_COLOR_COUNT == pictograph::PALETTE_SPAN as usize);

pub const DEFAULT_DERIVED_FACE_SEEDS: ThemeSeeds = ThemeSeeds {
    primary: ThemeColor::rgb(0x33, 0x66, 0xC8),
    secondary: ThemeColor::rgb(0x2E, 0x9D, 0xA6),
    tertiary: ThemeColor::rgb(0xE0, 0xA8, 0x46),
    neutral: ThemeColor::rgb(0x10, 0x14, 0x22),
    text_header: None,
    text_body: None,
    success: ThemeColor::rgb(0x4F, 0xB3, 0x6E),
    danger: ThemeColor::rgb(0xD5, 0x4E, 0x4E),
    dark: true,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DerivedFacePalette {
    colors: [[u8; 4]; DERIVED_FACE_COLOR_COUNT],
}

impl DerivedFacePalette {
    pub const fn new(colors: [[u8; 4]; DERIVED_FACE_COLOR_COUNT]) -> Self {
        Self { colors }
    }

    pub fn from_seeds(seeds: &ThemeSeeds) -> Self {
        Self::from_palette(&derive_palette(seeds))
    }

    pub fn from_palette(palette: &Palette) -> Self {
        Self::from_roles(
            [palette.primary, palette.secondary, palette.tertiary],
            [palette.success, palette.danger],
            palette.text,
        )
    }

    pub fn from_roles(accents: [ThemeColor; 3], status: [ThemeColor; 2], companion: ThemeColor) -> Self {
        let [primary, secondary, tertiary] = accents;
        let [success, danger] = status;
        Self::new([
            primary.to_array(),
            secondary.to_array(),
            tertiary.to_array(),
            success.to_array(),
            danger.to_array(),
            mix(primary, companion, 0.28).to_array(),
            mix(secondary, companion, 0.28).to_array(),
            mix(tertiary, companion, 0.28).to_array(),
        ])
    }

    pub const fn colors(self) -> [[u8; 4]; DERIVED_FACE_COLOR_COUNT] {
        self.colors
    }
}

impl Default for DerivedFacePalette {
    fn default() -> Self {
        Self::from_seeds(&DEFAULT_DERIVED_FACE_SEEDS)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeAccent {
    pub bg: [u8; 3],
    pub fg: [u8; 3],
}

pub const SELECTED: NodeAccent = NodeAccent {
    bg: [232, 150, 40],
    fg: [28, 22, 10],
};
pub const OPEN: NodeAccent = NodeAccent {
    bg: [58, 140, 94],
    fg: [238, 250, 243],
};
pub const CLOSED: NodeAccent = NodeAccent {
    bg: [166, 72, 72],
    fg: [250, 240, 240],
};
pub const IDLE: NodeAccent = NodeAccent {
    bg: [54, 92, 156],
    fg: [245, 247, 252],
};

pub const CAPTION_FG: [u8; 3] = [216, 222, 234];

pub fn accent(selected: bool, state: NodeState) -> NodeAccent {
    if selected {
        return SELECTED;
    }
    match state {
        NodeState::Open => OPEN,
        NodeState::Closed => CLOSED,
        NodeState::Idle => IDLE,
    }
}

const fn rgb_hex_bytes(rgb: [u8; 3]) -> [u8; 7] {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    [
        b'#',
        HEX[(rgb[0] >> 4) as usize],
        HEX[(rgb[0] & 0x0f) as usize],
        HEX[(rgb[1] >> 4) as usize],
        HEX[(rgb[1] & 0x0f) as usize],
        HEX[(rgb[2] >> 4) as usize],
        HEX[(rgb[2] & 0x0f) as usize],
    ]
}

static SELECTED_BG_HEX: [u8; 7] = rgb_hex_bytes(SELECTED.bg);
static OPEN_BG_HEX: [u8; 7] = rgb_hex_bytes(OPEN.bg);
static CLOSED_BG_HEX: [u8; 7] = rgb_hex_bytes(CLOSED.bg);
static IDLE_BG_HEX: [u8; 7] = rgb_hex_bytes(IDLE.bg);

pub(crate) fn bg_hex(selected: bool, state: NodeState) -> &'static str {
    let bytes: &'static [u8; 7] = if selected {
        &SELECTED_BG_HEX
    } else {
        match state {
            NodeState::Open => &OPEN_BG_HEX,
            NodeState::Closed => &CLOSED_BG_HEX,
            NodeState::Idle => &IDLE_BG_HEX,
        }
    };
    std::str::from_utf8(bytes).expect("generated hexadecimal CSS colors are UTF-8")
}

pub fn state_slug(selected: bool, state: NodeState) -> &'static str {
    if selected {
        return "selected";
    }
    match state {
        NodeState::Open => "open",
        NodeState::Closed => "closed",
        NodeState::Idle => "idle",
    }
}

pub fn rgb(c: [u8; 3]) -> String {
    format!("rgb({}, {}, {})", c[0], c[1], c[2])
}

pub fn unit(c: [u8; 3]) -> [f32; 3] {
    [
        f32::from(c[0]) / 255.0,
        f32::from(c[1]) / 255.0,
        f32::from(c[2]) / 255.0,
    ]
}

pub fn custom_property_declarations() -> String {
    let mut out = String::new();
    for (slug, a) in [
        ("idle", IDLE),
        ("open", OPEN),
        ("closed", CLOSED),
        ("selected", SELECTED),
    ] {
        out.push_str(&format!(
            "--node-{slug}-bg: {}; --node-{slug}-fg: {}; ",
            rgb(a.bg),
            rgb(a.fg)
        ));
    }
    out.push_str(&format!("--node-caption-fg: {};", rgb(CAPTION_FG)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_wins_over_every_activation_state() {
        for state in [NodeState::Open, NodeState::Closed, NodeState::Idle] {
            assert_eq!(accent(true, state), SELECTED);
            assert_eq!(state_slug(true, state), "selected");
        }
    }

    #[test]
    fn each_state_maps_to_its_own_accent() {
        assert_eq!(accent(false, NodeState::Open), OPEN);
        assert_eq!(accent(false, NodeState::Closed), CLOSED);
        assert_eq!(accent(false, NodeState::Idle), IDLE);
    }

    #[test]
    fn declarations_define_every_var_the_sheets_reference() {
        let decls = custom_property_declarations();
        for slug in ["idle", "open", "closed", "selected"] {
            assert!(
                decls.contains(&format!("--node-{slug}-bg:")),
                "missing {slug} bg"
            );
            assert!(
                decls.contains(&format!("--node-{slug}-fg:")),
                "missing {slug} fg"
            );
        }
        assert!(decls.contains("--node-caption-fg:"));
    }

    #[test]
    fn declarations_carry_the_palette_values() {
        let decls = custom_property_declarations();
        assert!(decls.contains("--node-selected-bg: rgb(232, 150, 40);"));
        assert!(decls.contains("--node-open-bg: rgb(58, 140, 94);"));
        assert!(decls.contains("--node-closed-bg: rgb(166, 72, 72);"));
        assert!(decls.contains("--node-idle-bg: rgb(54, 92, 156);"));
    }

    #[test]
    fn unit_normalizes_to_zero_one() {
        assert_eq!(unit([255, 0, 255]), [1.0, 0.0, 1.0]);
        let [r, g, b] = unit(OPEN.bg);
        assert!((r - 58.0 / 255.0).abs() < 1e-6);
        assert!((g - 140.0 / 255.0).abs() < 1e-6);
        assert!((b - 94.0 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn resolved_face_palette_keeps_selected_mode_roles_and_alpha() {
        let mut resolved = tincture::derive_palette_with(
            &DEFAULT_DERIVED_FACE_SEEDS,
            tincture::ModeProfile::HC_LIGHT,
        );
        resolved.primary = ThemeColor::rgba(24, 46, 81, 127);
        let faces = DerivedFacePalette::from_palette(&resolved);
        assert_eq!(faces.colors()[0], [24, 46, 81, 127]);
        assert_ne!(
            faces.colors()[5],
            DerivedFacePalette::from_seeds(&DEFAULT_DERIVED_FACE_SEEDS).colors()[5],
            "the companion color uses resolved text instead of rederiving the default dark mode"
        );
    }

    #[test]
    fn derived_face_palette_comes_from_theme_seeds() {
        let palette = DerivedFacePalette::from_seeds(&DEFAULT_DERIVED_FACE_SEEDS);
        let colors = palette.colors();
        assert_eq!(colors.len(), pictograph::PALETTE_SPAN as usize);
        assert_eq!(colors[0], [0x33, 0x66, 0xC8, 255]);
        assert_eq!(colors[1], [0x2E, 0x9D, 0xA6, 255]);
        assert_eq!(colors[2], [0xE0, 0xA8, 0x46, 255]);
        let distinct = colors.into_iter().collect::<std::collections::HashSet<_>>();
        assert_eq!(
            distinct.len(),
            colors.len(),
            "the default exposes eight visual choices"
        );
    }
}
