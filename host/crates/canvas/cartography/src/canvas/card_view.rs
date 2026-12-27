//! A board presents rectangles, including a rectangular stand-in for a summary.
//! The mount owns the association between that local occurrence and its original
//! item or fold. A frame can be read repeatedly by text, paint, events and AT.
use super::CardMotion;
use super::board_scene::{BoardFit, BoardRect, BoardScene, BoardTransform, card_size};
use scenery::{Camera, FrameStamp, SceneView, ViewId, ViewInput};
use sceno::{
    Footprint, InstanceId, ProjectedItem, Scene, Size2, SourceIx, SourceRef, Transform2, Vec2,
};
use scenotime::{Revision, SceneEpoch, SceneSnapshot, SceneTables};
use std::cell::Ref;
use std::collections::HashMap;

pub struct CardView {
    view: SceneView,
    tables: SceneTables,
    names: HashMap<String, InstanceId>,
    rows: Vec<Option<usize>>,
    revision: u64,
    viewport: Option<(Size2, BoardFit)>,
}

impl Default for CardView {
    fn default() -> Self {
        Self {
            // card_size already applies the score zoom or fixed screen scale.
            // Avoid converting back to world and multiplying by the zoom again.
            view: SceneView::new(
                ViewId::mint(),
                Size2::default(),
                scenery::ViewSettings {
                    pose: scenery::Pose {
                        sizing: scenery::Sizing::Screen,
                        stance: scenery::Stance::Upright,
                        ..Default::default()
                    },
                    ..Default::default()
                },
            ),
            tables: SceneSnapshot::from_dense(SceneEpoch(0), Revision(0), Scene::new())
                .expect("empty board")
                .tables,
            names: HashMap::new(),
            rows: Vec::new(),
            revision: 0,
            viewport: None,
        }
    }
}

impl CardView {
    pub(super) fn invalidate(&mut self) {
        self.viewport = None;
    }

    pub fn view(&self) -> &SceneView {
        &self.view
    }
    pub fn stamp(&self) -> FrameStamp {
        self.view.stamp()
    }
    pub fn instance(&self, name: &str) -> Option<InstanceId> {
        self.names.get(name).copied()
    }
    pub fn row(&self, id: InstanceId) -> Option<usize> {
        self.rows.get(id.0 as usize).copied().flatten()
    }
    pub fn rect(&self, name: &str) -> Option<BoardRect> {
        let rect = self.view.item(self.instance(name)?)?.bounds;
        Some(BoardRect::new(
            rect.origin.x,
            rect.origin.y,
            rect.size.w,
            rect.size.h,
        ))
    }

    fn update(
        &mut self,
        board: &CardMotion,
        scene: &BoardScene,
        size: Size2,
        fit: BoardFit,
        transform: BoardTransform,
    ) {
        let camera = Camera::flat(
            Vec2::new(transform.origin.0, transform.origin.1),
            transform.scale,
        );
        let tables = &mut self.tables;
        let mut changed = self.viewport.replace((size, fit)) != Some((size, fit))
            || self.view.camera() != camera
            || self.names.len() != scene.cards.len();
        for (row, card) in scene.cards.iter().enumerate() {
            let id = *self.names.entry(card.id.clone()).or_insert_with(|| {
                let id = InstanceId(tables.items.len() as u32);
                tables
                    .sources
                    .push(Some(SourceRef::new("board", card.id.clone())));
                tables.item_order.push(None);
                tables.items.push(None);
                self.rows.push(None);
                changed = true;
                id
            });
            let i = id.0 as usize;
            let (x, y) = scene.position(card, board);
            let (w, h) = card_size(card, fit.card_scale.unwrap_or(transform.scale));
            let footprint = Footprint::Rect {
                size: Size2::new(w, h),
            };
            let at = Transform2::translation(x, y);
            if self.rows[i] != Some(row)
                || tables.items[i]
                    .as_ref()
                    .is_none_or(|item| item.transform != at || item.footprint != footprint)
            {
                tables.items[i] = Some(ProjectedItem {
                    source: SourceIx(id.0),
                    space: Scene::WORLD,
                    transform: at,
                    footprint,
                    representation: sceno::Representation::Card,
                    layer: 0,
                    visible: true,
                    hit: None,
                    channels: vec![],
                });
                tables.item_order[i] = Some(row as i32);
                self.rows[i] = Some(row);
                changed = true;
            }
        }
        if !changed && self.revision != 0 {
            return;
        }
        self.names.retain(|name, id| {
            let i = id.0 as usize;
            let stays = self.rows[i]
                .and_then(|row| scene.cards.get(row))
                .is_some_and(|card| card.id == *name);
            if !stays {
                tables.items[i] = None;
                tables.item_order[i] = None;
                tables.sources[i] = None;
                self.rows[i] = None;
            }
            stays
        });
        self.revision += 1;
        self.view.resize(size);
        self.view.set_camera(camera);
        self.view.present(&ViewInput::new(
            board.shifter().epoch(),
            Revision(self.revision),
            tables,
        ));
    }
}

impl BoardScene {
    /// Read the frame the host displayed, without resampling moving bodies.
    /// A move and release may both arrive between two paints.
    pub fn displayed<'a>(
        &self,
        board: &'a CardMotion,
        width: u32,
        height: u32,
        fit: BoardFit,
    ) -> Result<Ref<'a, CardView>, FrameStamp> {
        let frame = board.cards.borrow();
        (frame.viewport == Some((Size2::new(width as f32, height as f32), fit)))
            .then_some(())
            .ok_or_else(|| frame.stamp())?;
        Ok(frame)
    }

    /// Keep a flat gesture camera relative to the board's fit so resizes can
    /// still fit the same content. The fit zooms around the viewport centre.
    pub fn camera_fit(
        &self,
        board: &CardMotion,
        size: (u32, u32),
        fit: BoardFit,
        camera: Camera,
    ) -> BoardFit {
        let (w, h) = (size.0 as f32, size.1 as f32);
        let base = self.view_transform(board, w, h, fit.camera(1.0, (0.0, 0.0)));
        let zoom = camera.zoom / base.scale;
        let centered = self.view_transform(board, w, h, fit.camera(zoom, (0.0, 0.0)));
        fit.camera(
            zoom,
            (
                camera.offset.x - centered.origin.0,
                camera.offset.y - centered.origin.1,
            ),
        )
    }

    pub fn present<'a>(
        &self,
        board: &'a CardMotion,
        width: u32,
        height: u32,
        fit: BoardFit,
    ) -> Ref<'a, CardView> {
        let size = Size2::new(width as f32, height as f32);
        let transform = self.view_transform(board, size.w, size.h, fit);
        board
            .cards
            .borrow_mut()
            .update(board, self, size, fit, transform);
        board.cards.borrow()
    }
}
