#![doc(html_root_url = "https://docs.rs/incipit/0.0.1")]

pub use curation;
#[cfg(feature = "application")]
pub mod application;
#[cfg(feature = "graph")]
pub mod collections;
#[cfg(feature = "view")]
pub mod view;
#[cfg(feature = "arrangement")]
pub mod forme;
#[cfg(feature = "graph")]
pub mod navigation;
#[cfg(feature = "graph")]
pub mod relations;
#[cfg(feature = "graph")]
pub mod roster;
#[cfg(feature = "graph")]
pub mod trail;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const STAGE: &str = "pre-alpha";

pub use chirograph::shelfmark::{
    SHELFMARK_V1_SCHEMA, ShelfmarkAuthorityV1, ShelfmarkError, ShelfmarkInputV1, ShelfmarkV1,
};
pub use catchment::{GraphId, SessionId};
