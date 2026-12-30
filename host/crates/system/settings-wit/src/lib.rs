//! The settings data contract. Conversion, guest crossings and RPC are independent.
#[forbid(unsafe_code)]
mod values {
    include!(concat!(env!("OUT_DIR"), "/values.rs"));
}

#[cfg(feature = "cross")]
pub use graphshell_endpoint::Cross;

pub mod bindings {
    pub use super::values::mere::script::settings::*;
    #[cfg(feature = "cross")]
    pub use crate::Cross;
    #[cfg(feature = "provider")]
    pub trait Handler {
        /// # Errors
        /// Reports unavailable settings or denial by the settings gate.
        fn snapshot(&mut self, reference: String) -> Result<SettingsSnapshot, Failure>;
        fn write(&mut self, request: WriteRequest) -> WriteOutcome;
    }
    #[cfg(feature = "wrpc")]
    pub use super::rpc::Client;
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

#[cfg(feature = "provider")]
mod provider;
#[cfg(feature = "provider")]
pub use provider::SettingsServer;
#[cfg(feature = "wrpc")]
mod rpc;
#[cfg(feature = "wrpc")]
pub use rpc::{MAX_FRAME, serve};
