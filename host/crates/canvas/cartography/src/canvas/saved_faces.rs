use super::{DerivedFacePalette, Face, face_icon};
pub use genet_livery::ImagePixels;
use kernel::{graph::Graph, types::ImageRef};
use paint_list_api::{IdNamespace, ImageKey, ImageResource, LayoutRect, PaintCmd};
use std::collections::HashMap;
use uuid::Uuid;

pub trait FaceProvider: Send + Sync {
    fn favicon(&self, _image: &ImageRef) -> Option<ImagePixels> {
        None
    }
    fn custom(&self, _member: Uuid, _kind: &str) -> Option<ImagePixels> {
        None
    }
}

#[derive(Default)]
pub struct SavedFaces {
    derived: HashMap<Uuid, std::cell::RefCell<(Vec<u8>, face_icon::DecodedIcon)>>,
    images: HashMap<Uuid, ImageKey>,
}

impl SavedFaces {
    pub fn resolve(
        graph: &Graph,
        saved: &pandect::CartographyGeometry,
        members: impl Iterator<Item = Uuid>,
        provider: Option<&dyn FaceProvider>,
    ) -> (Self, Vec<ImageResource>) {
        let mut faces = Self::default();
        let mut images = Vec::new();
        let sprites: HashMap<_, _> = saved.sprite_iter().collect();
        let explicit: HashMap<_, _> = saved.face_iter().collect();
        for id in members {
            let Some((_, node)) = graph.get_node_by_id(id) else {
                continue;
            };
            let choice = explicit
                .get(&id)
                .map(|code| Face::from_code(code))
                .or_else(|| sprites.contains_key(&id).then_some(Face::Sprite));
            let pixels = match choice {
                None | Some(Face::Bare) => continue,
                Some(Face::Derived) => {
                    faces
                        .derived
                        .entry(id)
                        .or_insert_with(|| face_icon::derive(node.url()).into());
                    continue;
                },
                Some(Face::Favicon) => node.favicon().and_then(|image| provider?.favicon(image)),
                Some(Face::Open { kind }) => provider.and_then(|host| host.custom(id, &kind)),
                Some(Face::Sprite) => sprites.get(&id).and_then(|url| sprite(url)),
            };
            if let Some(ImagePixels {
                width,
                height,
                data,
            }) = pixels
            {
                let key = ImageKey(IdNamespace(0), images.len() as u32);
                faces.images.insert(id, key);
                images.push(ImageResource {
                    key,
                    width,
                    height,
                    data,
                });
            }
        }
        (faces, images)
    }

    pub fn image(&self, id: Uuid) -> Option<ImageKey> {
        self.images.get(&id).copied()
    }

    pub fn draw_derived(&self, id: Uuid, bounds: LayoutRect, out: &mut Vec<PaintCmd>) {
        if let Some(entry) = self.derived.get(&id) {
            let (file, icon) = &mut *entry.borrow_mut();
            icon.draw(
                file,
                DerivedFacePalette::default(),
                face_icon::inset(bounds),
                out,
            );
        }
    }
}

#[cfg(feature = "image-decode")]
fn sprite(url: &str) -> Option<ImagePixels> {
    use genet_livery::ImageSourceLookup;
    HashMap::<String, Vec<u8>>::new().decoded(url)
}

#[cfg(not(feature = "image-decode"))]
fn sprite(_: &str) -> Option<ImagePixels> {
    None
}
