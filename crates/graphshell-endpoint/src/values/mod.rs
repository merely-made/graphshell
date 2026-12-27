#[allow(clippy::all, dead_code, unused, missing_docs)]
mod bound {
    use script_wire::*;
    include!(concat!(env!("OUT_DIR"), "/values.rs"));
}

mod convert;
mod projection;
mod scene;
mod score;
mod sheet;

pub use bound::{block_adapter, projections, scenes, scores, sheets, viewer};
pub use convert::Convert;
pub use script_wire::{Cross, size};

include!(concat!(env!("OUT_DIR"), "/cross.rs"));
