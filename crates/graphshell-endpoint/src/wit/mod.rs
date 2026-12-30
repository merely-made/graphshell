pub mod bindings;

mod carrier;
#[cfg(feature = "wrpc")]
mod client;
#[cfg(feature = "value-cross")]
mod guest;
mod server;
#[cfg(feature = "wit-testkit")]
pub mod testkit;
mod timer;

pub use crate::values::projections::{Failure, Notice};
pub use carrier::{SessionCalls, WitCarrier};
#[cfg(feature = "wrpc")]
pub use client::Calls;
#[cfg(feature = "wrpc")]
pub use server::serve;
pub use server::{SessionGate, WitServer};

use crate::values::Convert;

pub const MAX_VALUE: usize = 1024 * 1024;

pub const MAX_FRAME: usize = MAX_VALUE + 4096;

fn capped<T: serde::Serialize>(value: T) -> Result<T, Failure> {
    match crate::values::size(&value) {
        size if size > MAX_VALUE => Err(Failure::TooLarge(size as u64)),
        _ => Ok(value),
    }
}

fn convert<T>(value: impl Convert<T>) -> Result<T, Failure> {
    value.convert().map_err(Failure::Malformed)
}

#[test]
fn cap_reports_the_encoded_size_over_the_limit() {
    for n in MAX_VALUE - 1..=MAX_VALUE + 1 {
        // Three bytes for the list length at this boundary.
        let reply = capped(vec![0u8; n - 3]);
        if n <= MAX_VALUE {
            assert!(reply.is_ok());
        } else {
            assert_eq!(reply.unwrap_err(), Failure::TooLarge(n as u64));
        }
    }
}
