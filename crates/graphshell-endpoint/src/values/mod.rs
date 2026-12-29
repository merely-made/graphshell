//! Plain native WIT records. Domain, component and wire adapters are opt-in.
#[forbid(unsafe_code)]
mod bound {
    include!(concat!(env!("OUT_DIR"), "/values.rs"));
}
pub use bound::mere::script::{block_adapter, projections, scenes, scores, sheets, viewer};

#[cfg(feature = "value-convert")]
mod convert;
#[cfg(feature = "value-convert")]
mod projection;
#[cfg(feature = "value-convert")]
mod scene;
#[cfg(feature = "value-convert")]
mod score;
#[cfg(feature = "value-convert")]
mod sheet;

#[cfg(feature = "value-convert")]
pub use convert::Convert;

#[cfg(feature = "value-cross")]
pub use crate::Cross;
#[cfg(feature = "value-cross")]
include!(concat!(env!("OUT_DIR"), "/cross.rs"));

#[cfg(feature = "value-wire")]
pub use script_wire::size;
#[cfg(feature = "value-wire")]
mod wire {
    macro_rules! codecs {
        ($($interface:ident),*) => { $(
            #[allow(clippy::all, unused_imports)]
            mod $interface {
                use crate::values::$interface::*;
                use script_wire::*;
                include!(concat!(env!("OUT_DIR"), "/", stringify!($interface), ".rs"));
            }
        )* };
    }
    codecs!(scenes, scores, sheets, projections, block_adapter, viewer);
}
