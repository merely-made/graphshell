use std::cell::RefCell;

use crate::bindings::Failure;
use crate::{SettingsCalls, native_outcome, native_snapshot, wire_request};
use surface_api::settings::{
    RevisionedSettingsProvider, RevisionedSettingsSnapshot, RevisionedSettingsWriteRequest,
    RevisionedWriteOutcome, SettingsUnavailable,
};
use workbench::SettingsRef;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
}

pub trait SettingsGate {
    fn admit(&mut self, reference: &SettingsRef, access: Access) -> Result<(), String>;
}

pub struct Remote<C>(RefCell<C>);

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
