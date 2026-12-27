#[allow(clippy::all, dead_code, unused, missing_docs)]
pub mod bindings {
    pub use script_wire::Cross;
    use script_wire::*;
    include!(concat!(env!("OUT_DIR"), "/settings.rs"));
}

include!(concat!(env!("OUT_DIR"), "/cross.rs"));

mod convert;
#[cfg(feature = "testkit")]
pub mod testkit;

use std::cell::RefCell;

use surface_api::settings::{
    RevisionedSettingsProvider, RevisionedSettingsSnapshot, RevisionedSettingsWriteRequest,
    RevisionedWriteOutcome, SettingsUnavailable,
};
use script_wire::{Serve, Transport};
use workbench::SettingsRef;

use bindings::{Client, Failure, Handler, Refusal, SettingsSnapshot, WriteOutcome, WriteRequest};
pub use convert::{
    native_outcome, native_request, native_snapshot, wire_outcome, wire_request, wire_snapshot,
};

pub const MAX_FRAME: usize = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
}

pub trait SettingsGate {
    fn admit(&mut self, reference: &SettingsRef, access: Access) -> Result<(), String>;
}

pub struct SettingsServer<P, G> {
    pub provider: P,
    pub gate: G,
}

impl<P, G> SettingsServer<P, G> {
    pub fn new(provider: P, gate: G) -> Self {
        Self { provider, gate }
    }
}

impl<P: RevisionedSettingsProvider, G: SettingsGate> Handler for SettingsServer<P, G> {
    fn snapshot(&mut self, reference: String) -> Result<SettingsSnapshot, Failure> {
        let reference = SettingsRef(reference);
        self.gate
            .admit(&reference, Access::Read)
            .map_err(Failure::Denied)?;
        self.provider
            .snapshot(&reference)
            .map(|s| wire_snapshot(&s))
            .map_err(|u| Failure::Unavailable(u.message))
    }

    fn write(&mut self, request: WriteRequest) -> WriteOutcome {
        let reference = SettingsRef(request.reference.clone());
        if let Err(message) = self.gate.admit(&reference, Access::Write) {
            return WriteOutcome::Denied(Refusal {
                request_id: request.request_id,
                message,
            });
        }
        wire_outcome(&self.provider.apply_revisioned(native_request(request)))
    }
}

pub fn serve<P, G>(server: &mut SettingsServer<P, G>, channel: impl Serve) -> std::io::Result<()>
where
    P: RevisionedSettingsProvider,
    G: SettingsGate,
{
    channel.serve(|frame| bindings::dispatch(server, frame))
}

pub trait SettingsCalls {
    fn snapshot(&mut self, reference: String) -> Result<Result<SettingsSnapshot, Failure>, String>;
    fn write(&mut self, request: WriteRequest) -> Result<WriteOutcome, String>;
}

impl<T: Transport> SettingsCalls for Client<T> {
    fn snapshot(&mut self, reference: String) -> Result<Result<SettingsSnapshot, Failure>, String> {
        Client::snapshot(self, reference).map_err(|e| e.to_string())
    }
    fn write(&mut self, request: WriteRequest) -> Result<WriteOutcome, String> {
        Client::write(self, request).map_err(|e| e.to_string())
    }
}

pub struct Remote<C>(RefCell<C>);

impl<T: Transport> Remote<Client<T>> {
    pub fn new(transport: T) -> Self {
        Self(RefCell::new(Client(transport)))
    }
}

impl<C: SettingsCalls> Remote<C> {
    pub fn over(calls: C) -> Self {
        Self(RefCell::new(calls))
    }

    pub fn calls(&mut self) -> &mut C {
        self.0.get_mut()
    }
}

impl<C: SettingsCalls> RevisionedSettingsProvider for Remote<C> {
    fn snapshot(
        &self,
        reference: &SettingsRef,
    ) -> Result<RevisionedSettingsSnapshot, SettingsUnavailable> {
        let message = match self.0.borrow_mut().snapshot(reference.0.clone()) {
            Ok(Ok(s)) => return Ok(native_snapshot(s)),
            Ok(Err(Failure::Denied(m))) => format!("denied: {m}"),
            Ok(Err(Failure::Unavailable(m))) => m,
            Err(e) => format!("disconnected: {e}"),
        };
        Err(SettingsUnavailable { message })
    }

    fn apply_revisioned(
        &mut self,
        request: RevisionedSettingsWriteRequest,
    ) -> RevisionedWriteOutcome {
        match self.0.get_mut().write(wire_request(&request)) {
            Ok(outcome) => native_outcome(outcome),
            Err(e) => RevisionedWriteOutcome::Unavailable {
                request_id: request.request_id,
                reason: SettingsUnavailable {
                    message: format!("disconnected: {e}"),
                },
            },
        }
    }
}
