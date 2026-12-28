use super::*;
use cartography::canvas::saved_faces::SavedFaces;
use scenery::paint::{Canvas, Face, ItemLook, LookSource, Painter, Resources, layout_rect};
use scenery::{ItemGeometry, links::LinkGeometry};

#[derive(Default)]
pub(super) struct Faces {
    pub members: Vec<Option<Uuid>>,
    pub bound: SavedFaces,
    pub resources: Arc<Resources>,
}

impl Faces {
    pub fn bind(&mut self, source: &GraphSource, scene: &cartography::saved_scene::SavedSceneV3) {
        let (bound, images) = SavedFaces::resolve(
            &source.graph,
            &scene.cartography,
            self.members.iter().flatten().copied(),
            source.faces.as_deref(),
        );
        self.bound = bound;
        self.resources = Arc::new(Resources {
            images,
            ..Default::default()
        });
    }
}

pub(super) struct Looks<'a> {
    pub colors: &'a [ColorF],
    pub style: &'a PaintStyle,
    pub selected: Option<usize>,
    pub faces: &'a Faces,
}

impl LookSource for Looks<'_> {
    fn item(&self, id: InstanceId) -> ItemLook<'_> {
        let row = id.0 as usize;
        ItemLook {
            fill: Some(self.colors[row]),
            ring: (self.selected == Some(row)).then_some(self.style.selected),
            face: self
                .faces
                .members
                .get(row)
                .copied()
                .flatten()
                .and_then(|member| self.faces.bound.image(member))
                .map(Face::Image),
            ..Default::default()
        }
    }
}

pub(super) struct FrontPainter<'a> {
    pub standard: StandardPainter<'a>,
    pub faces: &'a Faces,
    pub paths: Vec<sprigging::PaintCmd>,
}

impl Painter for FrontPainter<'_> {
    fn link(&mut self, link: &LinkGeometry, out: &mut Canvas) {
        self.standard.link(link, out);
    }

    fn item(&mut self, item: &ItemGeometry, out: &mut Canvas) {
        self.standard.item(item, out);
        if let Some(Some(id)) = self.faces.members.get(item.instance.0 as usize) {
            self.faces
                .bound
                .draw_derived(*id, layout_rect(item.bounds), &mut self.paths);
            if !self.paths.is_empty() {
                out.extend(self.paths.drain(..), item.bounds);
            }
        }
    }

    fn item_over(&mut self, item: &ItemGeometry, filled: bool, out: &mut Canvas) {
        self.standard.item_over(item, filled, out);
    }
}
