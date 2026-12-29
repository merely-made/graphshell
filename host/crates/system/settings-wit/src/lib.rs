//! The settings data contract. Conversion, guest crossings and RPC are independent.
#[forbid(unsafe_code)]
mod values {
    include!(concat!(env!("OUT_DIR"), "/values.rs"));
}

#[cfg(feature = "cross")]
pub use graphshell_endpoint::Cross;

#[allow(clippy::all, dead_code, unused, missing_docs)]
pub mod bindings {
    pub use super::values::mere::script::settings::*;
    #[cfg(feature = "cross")]
    pub use crate::Cross;
    #[cfg(feature = "rpc")]
    use script_wire::*;
    #[cfg(feature = "rpc")]
    include!(concat!(env!("OUT_DIR"), "/settings.rs"));
}

#[cfg(feature = "cross")]
include!(concat!(env!("OUT_DIR"), "/cross.rs"));

#[cfg(feature = "convert")]
mod convert;
#[cfg(feature = "convert")]
pub use convert::{
    native_outcome, native_request, native_snapshot, wire_outcome, wire_request, wire_snapshot,
};
#[cfg(feature = "testkit")]
pub mod testkit;

use bindings::{Failure, SettingsSnapshot, WriteOutcome, WriteRequest};

pub trait SettingsCalls {
    fn snapshot(&mut self, reference: String) -> Result<Result<SettingsSnapshot, Failure>, String>;
    fn write(&mut self, request: WriteRequest) -> Result<WriteOutcome, String>;
}

#[cfg(feature = "convert")]
mod owner;
#[cfg(feature = "convert")]
pub use owner::{Access, Remote, SettingsGate};

#[cfg(feature = "rpc")]
mod rpc;
#[cfg(feature = "rpc")]
pub use rpc::{MAX_FRAME, SettingsServer, serve};
