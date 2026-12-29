#[allow(clippy::all, dead_code, unused, missing_docs)]
pub mod bindings {
    pub use crate::values::projections::*;
    use script_wire::*;
    include!(concat!(env!("OUT_DIR"), "/projection_session.rs"));
}

mod carrier;
mod client;
#[cfg(feature = "value-cross")]
mod guest;
mod server;
#[cfg(feature = "wit-testkit")]
pub mod testkit;
mod timer;

pub use crate::values::projections::{Failure, Notice};
pub use carrier::{SessionCalls, WitCarrier};
pub use client::Calls;
pub use server::{SessionGate, WitServer, serve};

use script_wire::Wire;

use crate::values::Convert;

pub const MAX_VALUE: usize = 1024 * 1024;

pub const MAX_FRAME: usize = MAX_VALUE + 4096;

fn capped<T: Wire>(value: T) -> Result<T, Failure> {
    match script_wire::size(&value) {
        size if size > MAX_VALUE => Err(Failure::TooLarge(size as u64)),
        _ => Ok(value),
    }
}

fn convert<T>(value: impl Convert<T>) -> Result<T, Failure> {
    value.convert().map_err(Failure::Malformed)
}
