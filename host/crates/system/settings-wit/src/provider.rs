use surface_api::settings::RevisionedSettingsProvider;
use workbench::SettingsRef;

use crate::bindings::{Failure, Handler, Refusal, SettingsSnapshot, WriteOutcome, WriteRequest};
use crate::{Access, SettingsGate, native_request, wire_outcome, wire_snapshot};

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
