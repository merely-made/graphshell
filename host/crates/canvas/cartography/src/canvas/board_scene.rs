use netrender::Scene;
use paint_list_api::{
    ColorF, CommonPlacement, DeviceIntSize, LayoutPoint, LayoutRect, PaintCmd, PaintList, RectItem,
};
use paint_list_render::{CompositeLayer, composite_paint_layers};

use crate::canvas::build::qual;

use crate::canvas::board_relations::{BoardRelation, Edge};
use crate::canvas::card_motion::{BoardItem, CardMotion};

pub const BOARD_GROUND: [f32; 4] = [0.025, 0.045, 0.057, 1.0];
pub const UNSIZED_CARD: (f32, f32) = (120.0, 80.0);
const LEAD_CARD: [f32; 4] = [0.16, 0.31, 0.35, 1.0];
const CARD: [f32; 4] = [0.23, 0.28, 0.38, 1.0];
const HELD_EDGE: [f32; 4] = [0.85, 0.72, 0.35, 1.0];
const SHADOW: [f32; 4] = [0.01, 0.02, 0.025, 0.45];
const COLLIDABLE_EDGE: [f32; 4] = [0.78, 0.61, 0.31, 0.9];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoardRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl BoardRect {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum BoardFootprint {
    Rect { width: f32, height: f32 },
    Other { bounds: Option<BoardRect> },
}

impl BoardFootprint {
    pub fn bounds(&self) -> Option<BoardRect> {
        match self {
            BoardFootprint::Rect { width, height } => {
                Some(BoardRect::new(-width / 2.0, -height / 2.0, *width, *height))
            },
            BoardFootprint::Other { bounds } => *bounds,
        }
    }
}

impl From<&sceno::Footprint> for BoardFootprint {
    fn from(footprint: &sceno::Footprint) -> Self {
        match footprint {
            sceno::Footprint::Rect { size } => BoardFootprint::Rect {
                width: size.w,
                height: size.h,
            },
            other => BoardFootprint::Other {
                bounds: other.bounds().map(|rect| {
                    BoardRect::new(rect.origin.x, rect.origin.y, rect.size.w, rect.size.h)
                }),
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoardCard {
    pub id: String,
    pub title: String,
    pub slot: (f32, f32),
    pub site: String,
    pub footprint: BoardFootprint,
    pub pinned: bool,
    pub lead: bool,
    pub folded: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoardBackdrop {
    pub rect: BoardRect,
    pub kind: String,
    pub collidable: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoardScene {
    pub bounds: BoardRect,
    pub backdrops: Vec<BoardBackdrop>,
    pub cards: Vec<BoardCard>,
    pub relations: Vec<BoardRelation>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoardFit {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
    pub frame_edges: bool,
    pub zoom: f32,
    pub pan: (f32, f32),
    pub card_scale: Option<f32>,
}

impl BoardFit {
    pub fn new(left: f32, right: f32, top: f32, bottom: f32) -> Self {
        Self {
            left,
            right,
            top,
            bottom,
            frame_edges: true,
            zoom: 1.0,
            pan: (0.0, 0.0),
            card_scale: None,
        }
    }

    pub fn fixed_cards(mut self, scale: f32) -> Self {
        self.card_scale = Some(scale);
        self
    }

    pub fn camera(mut self, zoom: f32, pan: (f32, f32)) -> Self {
        self.zoom = zoom;
        self.pan = pan;
        self
    }

    pub fn framing_bounds(mut self) -> Self {
        self.frame_edges = false;
        self
    }

    pub fn transform(&self, bounds: BoardRect, width: f32, height: f32) -> BoardTransform {
        let mut camera = self.fitted(bounds, width, height);
        camera.zoom_about(
            sceno::Vec2::new(width * 0.5, height * 0.5),
            camera.zoom * self.zoom,
        );
        camera.pan(sceno::Vec2::new(self.pan.0, self.pan.1));
        BoardTransform {
            scale: camera.zoom,
            origin: (camera.offset.x, camera.offset.y),
        }
    }

    fn fitted(&self, bounds: BoardRect, width: f32, height: f32) -> scenery::Camera {
        let settings = scenery::FitSettings::board(scenery::Insets {
            left: self.left,
            right: self.right,
            top: self.top,
            bottom: self.bottom,
        });
        scenery::fit_rect(
            &scenery::Camera::default(),
            sceno::Size2::new(width, height),
            sceno::Rect::new(
                sceno::Vec2::new(bounds.x, bounds.y),
                sceno::Size2::new(bounds.width, bounds.height),
            ),
            &settings,
        )
        .unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoardTransform {
    pub scale: f32,
    pub origin: (f32, f32),
}

impl BoardTransform {
    pub fn to_viewport(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (
            self.origin.0 + x * self.scale,
            self.origin.1 + y * self.scale,
        )
    }
}

impl BoardScene {
    pub fn items(&self) -> Vec<BoardItem> {
        self.cards
            .iter()
            .map(|card| BoardItem {
                id: card.id.clone(),
                slot: card.slot,
                site: card.site.clone(),
            })
            .collect()
    }

    pub fn position(&self, card: &BoardCard, board: &CardMotion) -> (f32, f32) {
        board.position(&card.id).unwrap_or(card.slot)
    }

    pub fn overlaps(&self, board: &CardMotion) -> usize {
        let bounds: Vec<(f32, f32, f32, f32)> = self
            .cards
            .iter()
            .filter_map(|card| {
                let (x, y) = self.position(card, board);
                let local = card.footprint.bounds()?;
                Some((
                    x + local.x,
                    y + local.y,
                    x + local.x + local.width,
                    y + local.y + local.height,
                ))
            })
            .collect();
        bounds
            .iter()
            .enumerate()
            .map(|(index, &(left, top, right, bottom))| {
                bounds[index + 1..]
                    .iter()
                    .filter(|&&(other_left, other_top, other_right, other_bottom)| {
                        left < other_right
                            && other_left < right
                            && top < other_bottom
                            && other_top < bottom
                    })
                    .count()
            })
            .sum()
    }

    pub fn frame(&self) -> BoardRect {
        let mut extents = self
            .cards
            .iter()
            .filter_map(|card| {
                let local = card.footprint.bounds()?;
                Some(BoardRect::new(
                    card.slot.0 + local.x,
                    card.slot.1 + local.y,
                    local.width,
                    local.height,
                ))
            })
            .chain((self.bounds.width > 0.0 || self.bounds.height > 0.0).then_some(self.bounds));
        let Some(first) = extents.next() else {
            return self.bounds;
        };
        let (mut x0, mut y0) = (first.x, first.y);
        let (mut x1, mut y1) = (first.x + first.width, first.y + first.height);
        for rect in extents {
            x0 = x0.min(rect.x);
            y0 = y0.min(rect.y);
            x1 = x1.max(rect.x + rect.width);
            y1 = y1.max(rect.y + rect.height);
        }
        BoardRect::new(x0, y0, x1 - x0, y1 - y0)
    }

    pub(crate) fn framed(&self, fit: BoardFit, board: &CardMotion) -> BoardRect {
        if fit.card_scale.is_some() {
            return self.held_frame(board);
        }
        if fit.frame_edges {
            self.frame()
        } else {
            self.bounds
        }
    }

    pub fn view_transform(
        &self,
        board: &CardMotion,
        width: f32,
        height: f32,
        fit: BoardFit,
    ) -> BoardTransform {
        fit.transform(self.framed(fit, board), width, height)
    }

    pub fn card_rects(
        &self,
        board: &CardMotion,
        width: u32,
        height: u32,
        fit: BoardFit,
    ) -> Vec<(String, String, BoardRect)> {
        self.card_placements(board, width, height, fit)
            .map(|(card, rect)| (card.id.clone(), card.labelled(), rect))
            .collect()
    }

    fn card_placements<'a>(
        &'a self,
        board: &'a CardMotion,
        width: u32,
        height: u32,
        fit: BoardFit,
    ) -> impl Iterator<Item = (&'a BoardCard, BoardRect)> + 'a {
        let frame = self.present(board, width, height, fit);
        self.cards
            .iter()
            .filter_map(move |card| Some((card, frame.rect(&card.id)?)))
    }

    fn card_placement(
        &self,
        board: &CardMotion,
        card: &BoardCard,
        fit: BoardFit,
        transform: BoardTransform,
    ) -> BoardRect {
        let (center_x, center_y) = transform.to_viewport(self.position(card, board));
        let (width, height) = card_size(card, fit.card_scale.unwrap_or(transform.scale));
        BoardRect::new(
            center_x - width * 0.5,
            center_y - height * 0.5,
            width,
            height,
        )
    }

    pub fn title_intersects_viewport(
        &self,
        board: &CardMotion,
        card: &BoardCard,
        (width, height): (u32, u32),
        fit: BoardFit,
        transform: BoardTransform,
    ) -> bool {
        let rect = self.card_placement(board, card, fit, transform);
        text::title_intersects_viewport(rect, width, height)
    }

    fn ground(&self, board: &CardMotion, width: u32, height: u32, fit: BoardFit) -> Vec<Fill> {
        let mut fills = vec![Fill([0.0, 0.0, width as f32, height as f32], BOARD_GROUND)];
        if self.cards.is_empty() && self.backdrops.is_empty() {
            return fills;
        }
        let transform = fit.transform(self.framed(fit, board), width as f32, height as f32);
        let scale = transform.scale;
        for backdrop in &self.backdrops {
            let (x0, y0) = transform.to_viewport((backdrop.rect.x, backdrop.rect.y));
            let x1 = x0 + backdrop.rect.width * scale;
            let y1 = y0 + backdrop.rect.height * scale;
            fills.push(Fill([x0, y0, x1, y1], backdrop_color(&backdrop.kind)));
            if backdrop.collidable {
                let stroke = 2.0;
                fills.push(Fill([x0, y0, x1, y0 + stroke], COLLIDABLE_EDGE));
                fills.push(Fill([x0, y1 - stroke, x1, y1], COLLIDABLE_EDGE));
                fills.push(Fill([x0, y0, x0 + stroke, y1], COLLIDABLE_EDGE));
                fills.push(Fill([x1 - stroke, y0, x1, y1], COLLIDABLE_EDGE));
            }
        }
        fills.retain(|fill| fill.intersects_viewport(width, height));
        fills
    }

    fn card_fills<'a>(
        &'a self,
        board: &'a CardMotion,
        width: u32,
        height: u32,
        fit: BoardFit,
    ) -> impl Iterator<Item = Fill> + 'a {
        self.card_placements(board, width, height, fit)
            .flat_map(|(card, rect)| {
                let (left, top) = (rect.x, rect.y);
                let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
                let held = card.pinned.then_some(Fill(
                    [left - 3.0, top - 3.0, right + 3.0, bottom + 3.0],
                    HELD_EDGE,
                ));
                let shadow = Fill([left - 5.0, top + 6.0, right + 5.0, bottom + 11.0], SHADOW);
                let body = Fill(
                    [left, top, right, bottom],
                    if card.lead { LEAD_CARD } else { CARD },
                );
                [held, Some(shadow), Some(body)].into_iter().flatten()
            })
            .filter(move |fill| fill.intersects_viewport(width, height))
    }

    pub fn paint(&self, board: &CardMotion, width: u32, height: u32, fit: BoardFit) -> Scene {
        let mut scene = Scene::new(width, height);
        for Fill([x0, y0, x1, y1], color) in self.ground(board, width, height, fit) {
            scene.push_rect(x0, y0, x1, y1, color);
        }
        for edge in self.edges(board, width, height, fit) {
            edge.push(&mut scene);
        }
        for Fill([x0, y0, x1, y1], color) in self.card_fills(board, width, height, fit) {
            scene.push_rect(x0, y0, x1, y1, color);
        }
        scene
    }

    pub fn paint_titled(
        &self,
        board: &CardMotion,
        width: u32,
        height: u32,
        fit: BoardFit,
        text: &mut BoardText,
    ) -> Result<Scene, paint_list_render::TranslationError> {
        let rect = |Fill([x0, y0, x1, y1], [r, g, b, a]): Fill| {
            PaintCmd::DrawRect(RectItem {
                placement: CommonPlacement::new(LayoutRect::new(
                    LayoutPoint::new(x0, y0),
                    LayoutPoint::new(x1, y1),
                )),
                color: ColorF::new(r, g, b, a),
            })
        };
        let mut rects: Vec<PaintCmd> = self
            .ground(board, width, height, fit)
            .into_iter()
            .map(rect)
            .collect();
        rects.extend(
            self.edges(board, width, height, fit)
                .iter()
                .map(Edge::command),
        );
        rects.extend(self.card_fills(board, width, height, fit).map(rect));
        let viewport = DeviceIntSize::new(width as i32, height as i32);
        let titles = text.titles(
            self.card_placements(board, width, height, fit),
            width,
            height,
        );
        let mut layers = vec![CompositeLayer::commands_only(&rects)];
        if let Some(titles) = titles.as_ref() {
            layers.push(CompositeLayer {
                commands: titles.commands(),
                fonts: titles.fonts(),
                images: titles.images(),
            });
        }
        composite_paint_layers(viewport, &layers).map(|translated| translated.scene)
    }
}

impl BoardCard {
    pub fn labelled(&self) -> String {
        if self.folded == 0 {
            self.title.clone()
        } else {
            format!("{} +{}", self.title, self.folded)
        }
    }
}

pub(crate) fn card_size(card: &BoardCard, scale: f32) -> (f32, f32) {
    match card.footprint {
        BoardFootprint::Rect { width, height } => (width * scale, height * scale),
        BoardFootprint::Other { .. } => UNSIZED_CARD,
    }
}

pub(crate) struct Fill([f32; 4], [f32; 4]);

impl Fill {
    fn intersects_viewport(&self, width: u32, height: u32) -> bool {
        let [x0, y0, x1, y1] = self.0;
        !self.0.iter().all(|value| value.is_finite())
            || (x0.min(x1) <= width as f32 + 1.0
                && x0.max(x1) >= -1.0
                && y0.min(y1) <= height as f32 + 1.0
                && y0.max(y1) >= -1.0)
    }
}

pub struct BoardText {
    text: genet_livery::TextSystem,
    generation: u64,
    font_roles: String,
}

impl Default for BoardText {
    fn default() -> Self {
        Self::new()
    }
}

pub fn backdrop_color(kind: &str) -> [f32; 4] {
    const PALETTE: [[f32; 4]; 5] = [
        [0.10, 0.19, 0.22, 1.0],
        [0.16, 0.17, 0.25, 1.0],
        [0.18, 0.14, 0.20, 1.0],
        [0.13, 0.21, 0.17, 1.0],
        [0.22, 0.18, 0.12, 1.0],
    ];
    let hash = kind.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    PALETTE[hash as usize % PALETTE.len()]
}

#[cfg(test)]
#[path = "board_scene/tests.rs"]
mod tests;

#[path = "board_scene/text.rs"]
mod text;
