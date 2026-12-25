use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

use genet_livery::VectorImage;
use paint_list_api::{
    ColorF, CommonPlacement, LayoutPoint, LayoutRect, PaintCmd, PathCommand, PathData, PathItem,
    StrokeCap, StrokeJoin, StrokeStyle,
};

use super::{DerivedFacePalette, TextFacePalette};

pub const INLINE_FACE_MIN_DEVICE_PX: f32 = 8.0;

pub fn inline_face_style(device_scale: f32) -> String {
    let scale = if device_scale.is_finite() && device_scale > 0.0 {
        device_scale
    } else {
        1.0
    };
    let pixel = 1.0 / scale;
    let floor = INLINE_FACE_MIN_DEVICE_PX / scale;
    format!(
        "height: round(nearest, max({floor}px, 1cap), {pixel}px); width: auto; \
         vertical-align: baseline"
    )
}

pub fn inline_face_commands(
    file: &[u8],
    palette: DerivedFacePalette,
    device_scale: f32,
    rect: LayoutRect,
) -> Option<Vec<PaintCmd>> {
    let device_height = (rect.max.y - rect.min.y) * device_scale;
    let palette = pictograph::palette_from_rgba(palette.colors());
    pictograph::flat_icon::commands(file, &palette, device_height, rect).ok()
}

pub fn inline_face_url(address: &str) -> String {
    let mut url = String::with_capacity(5 + address.len() * 2);
    url.push_str("face:");
    for byte in address.bytes() {
        let _ = write!(url, "{byte:02x}");
    }
    url
}

pub fn inline_face_address(url: &str) -> Option<String> {
    let hex = url.strip_prefix("face:")?.as_bytes();
    if hex.len() % 2 != 0 {
        return None;
    }
    let nibble = |digit: u8| match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        _ => None,
    };
    let bytes = hex
        .chunks(2)
        .map(|pair| Some(nibble(pair[0])? << 4 | nibble(pair[1])?))
        .collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

#[derive(Debug)]
pub struct InlineFaces {
    palette: TextFacePalette,
    outline: Option<[u8; 4]>,
    made: Mutex<HashMap<(String, u32), Arc<InlineFace>>>,
}

impl InlineFaces {
    pub fn new(palette: TextFacePalette) -> Self {
        Self {
            palette,
            outline: None,
            made: Mutex::new(HashMap::new()),
        }
    }

    #[must_use]
    pub fn with_outline(mut self, color: [u8; 4]) -> Self {
        self.outline = Some(color);
        self
    }

    pub fn resolve(&self, url: &str, device_scale: f32) -> Option<Arc<InlineFace>> {
        let address = inline_face_address(url)?;
        let key = (address, device_scale.to_bits());
        let mut made = self
            .made
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(face) = made.get(&key) {
            return Some(face.clone());
        }
        let mut face = InlineFace::for_address(&key.0, self.palette, device_scale);
        if let Some(color) = self.outline {
            face = face.with_outline(color);
        }
        let face = Arc::new(face);
        made.insert(key, face.clone());
        Some(face)
    }
    pub fn resolve_image(&self, url: &str, device_scale: f32) -> Option<Arc<dyn VectorImage>> {
        self.resolve(url, device_scale)
            .map(|face| face as Arc<dyn VectorImage>)
    }

    pub fn rule(class: &str) -> String {
        format!("img.{class} {{ {} }}", inline_face_style(1.0))
    }
}

#[derive(Clone, Debug)]
pub struct InlineFace {
    file: Vec<u8>,
    palette: TextFacePalette,
    device_scale: f32,
    outline: Option<[u8; 4]>,
}

impl InlineFace {
    pub fn for_address(address: &str, palette: TextFacePalette, device_scale: f32) -> Self {
        let file = pictograph::derive(address.as_bytes()).expect("every address face encodes");
        Self::new(file, palette, device_scale)
    }

    pub fn new(file: Vec<u8>, palette: TextFacePalette, device_scale: f32) -> Self {
        let device_scale = if device_scale.is_finite() && device_scale > 0.0 {
            device_scale
        } else {
            1.0
        };
        Self {
            file,
            palette,
            device_scale,
            outline: None,
        }
    }

    #[must_use]
    pub fn with_outline(mut self, color: [u8; 4]) -> Self {
        self.outline = Some(color);
        self
    }

    pub fn file(&self) -> &[u8] {
        &self.file
    }
}

impl VectorImage for InlineFace {
    fn intrinsic_size(&self) -> (f32, f32) {
        (16.0, 16.0)
    }

    fn paint(&self, rect: LayoutRect) -> Vec<PaintCmd> {
        let mut commands =
            inline_face_commands(&self.file, self.palette.faces(), self.device_scale, rect)
                .unwrap_or_default();
        if let Some(color) = self.outline
            && self.palette.outlined().contains(&true)
        {
            commands.push(outline(rect, color, 1.0 / self.device_scale));
        }
        commands
    }
}

fn outline(rect: LayoutRect, [r, g, b, a]: [u8; 4], width: f32) -> PaintCmd {
    let inset = width / 2.0;
    let (x0, y0) = (rect.min.x + inset, rect.min.y + inset);
    let (x1, y1) = (rect.max.x - inset, rect.max.y - inset);
    let channel = |value: u8| f32::from(value) / 255.0;
    PaintCmd::DrawPath(PathItem {
        placement: CommonPlacement::new(rect),
        path: PathData {
            commands: vec![
                PathCommand::MoveTo(LayoutPoint::new(x0, y0)),
                PathCommand::LineTo(LayoutPoint::new(x1, y0)),
                PathCommand::LineTo(LayoutPoint::new(x1, y1)),
                PathCommand::LineTo(LayoutPoint::new(x0, y1)),
                PathCommand::Close,
            ],
        },
        fill: None,
        stroke: Some(StrokeStyle {
            color: ColorF::new(channel(r), channel(g), channel(b), channel(a)),
            width,
            cap: StrokeCap::Butt,
            join: StrokeJoin::Miter,
            dash: None,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::palette::ThemeColor;

    #[test]
    fn the_style_rounds_to_device_pixels_with_an_eight_pixel_floor() {
        assert_eq!(
            inline_face_style(1.0),
            "height: round(nearest, max(8px, 1cap), 1px); width: auto; vertical-align: baseline"
        );
        assert_eq!(
            inline_face_style(2.0),
            "height: round(nearest, max(4px, 1cap), 0.5px); width: auto; vertical-align: baseline"
        );
        assert_eq!(inline_face_style(0.0), inline_face_style(1.0));
    }

    #[test]
    fn the_device_height_picks_the_arm() {
        let face = pictograph::derive(b"https://example.test/").expect("face");
        let rect = LayoutRect::new(LayoutPoint::new(0.0, 0.0), LayoutPoint::new(10.0, 10.0));
        let palette = DerivedFacePalette::default();
        let draw = |scale| format!("{:?}", inline_face_commands(&face, palette, scale, rect));
        assert_ne!(draw(1.0), draw(2.0));
        assert_eq!(draw(1.0), draw(1.3));
    }

    #[test]
    fn one_address_one_url() {
        assert_eq!(inline_face_url("ab"), "face:6162");
        assert_ne!(inline_face_url("a"), inline_face_url("b"));
        let address = "file:///notes/é.md";
        assert_eq!(
            inline_face_address(&inline_face_url(address)).as_deref(),
            Some(address)
        );
        for other in ["https://a.test/", "face:6", "face:zz", "face:ff"] {
            assert_eq!(inline_face_address(other), None, "{other}");
        }
    }

    #[test]
    fn faces_resolve_only_their_own_urls_and_are_made_once() {
        let faces = InlineFaces::new(TextFacePalette::new(DerivedFacePalette::default(), &[]));
        let url = inline_face_url("https://example.test/");
        let first = faces.resolve(&url, 1.0).expect("a face url");
        assert!(Arc::ptr_eq(&first, &faces.resolve(&url, 1.0).unwrap()));
        assert!(!Arc::ptr_eq(&first, &faces.resolve(&url, 2.0).unwrap()));
        assert_eq!(
            first.file(),
            pictograph::derive(b"https://example.test/").unwrap().as_slice()
        );
        assert!(faces.resolve("https://example.test/a.png", 1.0).is_none());
    }

    #[test]
    fn an_inline_face_draws_the_canvas_face_and_outlines_only_when_asked() {
        let rect = LayoutRect::new(LayoutPoint::new(0.0, 0.0), LayoutPoint::new(10.0, 10.0));
        let grounds = [0x00, 0x80, 0xFF].map(ThemeColor::gray);
        let palette = TextFacePalette::new(DerivedFacePalette::default(), &grounds);
        assert!(palette.outlined().contains(&true));
        let face = InlineFace::for_address("https://example.test/", palette, 2.0);
        let plain = face.paint(rect);
        assert_eq!(
            Some(plain.clone()),
            inline_face_commands(face.file(), palette.faces(), 2.0, rect)
        );
        let ringed = face.clone().with_outline([0, 0, 0, 255]).paint(rect);
        assert_eq!(ringed.len(), plain.len() + 1);
        let held = TextFacePalette::new(DerivedFacePalette::default(), &[]);
        let quiet = InlineFace::for_address("https://example.test/", held, 2.0)
            .with_outline([0, 0, 0, 255])
            .paint(rect);
        assert_eq!(quiet.len(), plain.len());
    }
}
