use script_wire::{Serve, Transport};
use surface_api::settings::RevisionedSettingsProvider;
use workbench::SettingsRef;

use crate::bindings::{
    self, Client, Failure, Handler, Refusal, SettingsSnapshot, WriteOutcome, WriteRequest,
};
use crate::{
    Access, Remote, SettingsCalls, SettingsGate, native_request, wire_outcome, wire_snapshot,
};

pub const MAX_FRAME: usize = 1 << 20;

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

impl<T: Transport> SettingsCalls for Client<T> {
    fn snapshot(&mut self, reference: String) -> Result<Result<SettingsSnapshot, Failure>, String> {
        Client::snapshot(self, reference).map_err(|e| e.to_string())
    }
    fn write(&mut self, request: WriteRequest) -> Result<WriteOutcome, String> {
        Client::write(self, request).map_err(|e| e.to_string())
    }
}

impl<T: Transport> Remote<Client<T>> {
    pub fn new(transport: T) -> Self {
        Self::over(Client(transport))
    }
}
