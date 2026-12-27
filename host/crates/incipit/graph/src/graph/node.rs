use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

use uuid::Uuid;

use crate::address::{Address, address_from_url};
use crate::types::{ImageRef, ImageRole};

#[derive(Debug, Clone)]
pub struct SurfaceNode {
    pub container: periplus::Container<Uuid, Address>,

    pub images: BTreeMap<ImageRole, ImageRef>,
}

pub type Node = SurfaceNode;

impl Deref for SurfaceNode {
    type Target = periplus::Container<Uuid, Address>;

    fn deref(&self) -> &Self::Target {
        &self.container
    }
}

impl DerefMut for SurfaceNode {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.container
    }
}

impl SurfaceNode {
    pub fn image(&self, role: ImageRole) -> Option<&ImageRef> {
        self.images.get(&role)
    }

    pub fn favicon(&self) -> Option<&ImageRef> {
        self.image(ImageRole::Favicon)
    }

    pub fn preview(&self) -> Option<&ImageRef> {
        self.image(ImageRole::Preview)
    }

    pub fn set_image(&mut self, role: ImageRole, image: ImageRef) -> Option<ImageRef> {
        self.images.insert(role, image)
    }

    pub fn clear_image(&mut self, role: ImageRole) -> Option<ImageRef> {
        self.images.remove(&role)
    }

    pub fn primary_address(&self) -> &Address {
        self.addresses
            .first()
            .expect("Node invariant violated: no primary address")
    }

    pub fn url(&self) -> &str {
        self.primary_address().as_url_str()
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn test_stub(url: &str) -> Self {
        Self {
            container: periplus::Container::with_identity(Uuid::new_v4())
                .with_address_record(address_from_url(url))
                .with_title(url),
            images: BTreeMap::new(),
        }
    }
}
