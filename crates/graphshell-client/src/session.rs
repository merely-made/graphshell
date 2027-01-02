use chirograph::{
    AdvertisedAction, CapabilityProfile, Carrier, CarrierError, CarrierNotice, CarrierRequestBody,
    CarrierResponseBody, EndpointDescriptor, IntentResult, ProjectionSession, ResumeRequest,
};
use sceno::InstanceId;
use serde::Serialize;

use crate::action_draft::{ActionDraft, ActionDraftTarget};
use crate::core::{Outcome, Progress, SessionCore};
use crate::{ClientState, ResolvedPresentation};

pub struct RetainedEndpointSession {
    carrier: Option<Box<dyn Carrier>>,
    core: SessionCore,
}

impl RetainedEndpointSession {
    pub fn over(mut carrier: Box<dyn Carrier>, profile: CapabilityProfile) -> Result<Self, String> {
        let descriptor = match carrier
            .request(SessionCore::discover_request())
            .map_err(|error| error.to_string())?
        {
            CarrierResponseBody::Descriptor(descriptor) => descriptor,
            other => return Err(unexpected("descriptor", &other)),
        };
        Ok(Self {
            carrier: Some(carrier),
            core: SessionCore::from_descriptor(descriptor, profile),
        })
    }

    /// Borrow the admitted view for targeted lookups and saved-action
    /// validation without handing out the carrier.
    pub fn core(&self) -> &SessionCore {
        &self.core
    }

    pub fn descriptor(&self) -> &EndpointDescriptor {
        self.core.descriptor()
    }

    pub fn client(&self) -> &ClientState {
        self.core.client()
    }

    pub fn profile(&self) -> &CapabilityProfile {
        self.core.profile()
    }

    pub fn forget(&mut self, session: &ProjectionSession) {
        self.core.forget(session);
    }

    pub fn mount(&mut self, offer_index: usize) -> Result<ProjectionSession, String> {
        let start = self.core.mount(offer_index)?;
        match self.drive(start)? {
            Outcome::Mounted(session) => Ok(session),
            other => Err(misdriven("a mounted session", &other)),
        }
    }

    pub fn resnapshot(&mut self, session: &ProjectionSession) -> Result<(), String> {
        let start = self.core.resnapshot(session)?;
        match self.drive(start)? {
            Outcome::Resnapshotted => Ok(()),
            other => Err(misdriven("a refreshed snapshot", &other)),
        }
    }

    pub fn open_action_draft(
        &self,
        session: &ProjectionSession,
        target: InstanceId,
        intent: &str,
    ) -> Result<(ActionDraft, ActionDraftTarget), String> {
        self.core.open_action_draft(session, target, intent)
    }

    pub fn submit_action_draft(
        &mut self,
        target: &ActionDraftTarget,
        draft: &mut ActionDraft,
    ) -> Result<IntentResult, String> {
        let start = self.core.submit_action_draft(target, draft)?;
        match self.drive(start)? {
            Outcome::Intent(result) => Ok(*result),
            other => Err(misdriven("an intent result", &other)),
        }
    }

    pub fn resolve(
        &mut self,
        session: &ProjectionSession,
        instance: InstanceId,
    ) -> Result<ResolvedPresentation, String> {
        let start = self.core.resolve(session, instance)?;
        match self.drive(start)? {
            Outcome::Resolved(presentation) => Ok(*presentation),
            other => Err(misdriven("a resolved presentation", &other)),
        }
    }

    pub fn resolve_all(
        &mut self,
        session: &ProjectionSession,
    ) -> Result<Vec<(InstanceId, ResolvedPresentation)>, String> {
        let instances = self
            .core
            .client()
            .mounted(session)
            .ok_or_else(|| format!("Graphshell did not mount {}", session.0))?
            .scene
            .active_items_in_order()
            .into_iter()
            .map(|(instance, _)| instance)
            .collect::<Vec<_>>();
        instances
            .into_iter()
            .map(|instance| {
                self.resolve(session, instance)
                    .map(|value| (instance, value))
            })
            .collect()
    }

    pub fn invoke<T: Serialize>(
        &mut self,
        session: &ProjectionSession,
        target: InstanceId,
        action: &AdvertisedAction,
        payload: &T,
    ) -> Result<IntentResult, String> {
        let start = self.core.invoke(session, target, action, payload)?;
        match self.drive(start)? {
            Outcome::Intent(result) => Ok(*result),
            other => Err(misdriven("an intent result", &other)),
        }
    }

    pub fn wait_for_change(&mut self) -> Result<bool, String> {
        let heard = match self.carrier.as_deref_mut() {
            Some(carrier) => carrier.wait_for_notice(),
            None => return Err(CLOSED.to_string()),
        };
        let notice = self.observe(heard)?;
        self.resume(notice)
    }

    pub fn poll_for_change(&mut self) -> Result<bool, String> {
        let start = self.core.poll();
        self.drive(start)?;
        let mut changed = false;
        loop {
            let notice = self
                .carrier
                .as_mut()
                .and_then(|carrier| carrier.take_notice());
            let Some(notice) = notice else {
                break;
            };
            changed |= self.resume(notice)?;
        }
        Ok(changed)
    }

    pub fn close(mut self) -> Result<(), String> {
        let carrier_result = if self.carrier.is_some() {
            let start = self.core.close();
            let close = self.drive(start).map(|_| ());
            let mut carrier = self.carrier.take().expect("carrier was present");
            let shutdown = carrier
                .shutdown()
                .map_err(|error| format!("endpoint did not stop cleanly: {error}"));
            close.and(shutdown)
        } else {
            Ok(())
        };
        self.core.purge();
        carrier_result
    }

    pub fn carrier_mut(&mut self) -> Result<&mut (dyn Carrier + 'static), String> {
        self.carrier
            .as_deref_mut()
            .ok_or_else(|| CLOSED.to_string())
    }

    fn drive(&mut self, mut progress: Progress<Outcome>) -> Result<Outcome, String> {
        loop {
            match progress {
                Progress::Done(outcome) => return Ok(outcome),
                Progress::Refused(message) => return Err(message),
                Progress::Ask(body) => {
                    let answer = self.ask(body).inspect_err(|_| self.core.abandon())?;
                    progress = self.core.on_response(answer)?;
                },
            }
        }
    }

    fn ask(&mut self, body: CarrierRequestBody) -> Result<CarrierResponseBody, String> {
        let outcome = match self.carrier.as_deref_mut() {
            Some(carrier) => carrier.request(body),
            None => return Err(CLOSED.to_string()),
        };
        self.observe(outcome)
    }

    fn observe<T>(&mut self, outcome: Result<T, CarrierError>) -> Result<T, String> {
        match outcome {
            Ok(value) => Ok(value),
            Err(error) => {
                if error.is_disconnected() {
                    self.core.disconnect();
                } else if let Some(status) = error.lapse() {
                    self.core.lapse(status);
                }
                Err(error.to_string())
            },
        }
    }

    fn resume(&mut self, notice: CarrierNotice) -> Result<bool, String> {
        let start = self.core.resume_from_notice(notice)?;
        match self.drive(start)? {
            Outcome::Changed(changed) => Ok(changed),
            other => Err(misdriven("a resume result", &other)),
        }
    }
}

impl Drop for RetainedEndpointSession {
    fn drop(&mut self) {
        drop(self.carrier.take());
        self.core.purge();
    }
}

const CLOSED: &str = "endpoint carrier is closed";

pub fn resume_after_notice(
    carrier: &mut (dyn Carrier + 'static),
    client: &mut ClientState,
    notice: &CarrierNotice,
) -> Result<bool, String> {
    let Some(mut request) = resume_request_for_notice(client, notice)? else {
        return Ok(false);
    };
    for _ in 0..crate::core::RESUME_ATTEMPTS {
        let reply = match carrier
            .request(CarrierRequestBody::Resume(request))
            .map_err(|error| error.to_string())?
        {
            CarrierResponseBody::Resume(reply) => reply,
            other => return Err(unexpected("resume reply", &other)),
        };
        match client
            .apply_resume(&notice.session, reply)
            .map_err(|error| {
                format!(
                    "Graphshell rejected resume for {}: {error:?}",
                    notice.session.0
                )
            })? {
            crate::ResumeApplication::Current(_) | crate::ResumeApplication::Applied(_) => {
                return Ok(true);
            },
            crate::ResumeApplication::Resynchronize(next) => request = next,
        }
    }
    Err("endpoint did not produce an applicable resume after four attempts".into())
}

pub fn resume_request_for_notice(
    client: &mut ClientState,
    notice: &CarrierNotice,
) -> Result<Option<ResumeRequest>, String> {
    let acknowledged = client
        .acknowledgement(&notice.session)
        .ok_or_else(|| format!("revision notice names unknown session {}", notice.session.0))?;
    if notice.epoch == acknowledged.epoch && notice.revision <= acknowledged.revision {
        return Ok(None);
    }
    client.mark_stale(&notice.session);
    Ok(client.resume_request(&notice.session))
}

pub fn unexpected(expected: &str, actual: &CarrierResponseBody) -> String {
    format!(
        "endpoint returned {} while Graphshell expected {expected}",
        match actual {
            CarrierResponseBody::Descriptor(_) => "a descriptor",
            CarrierResponseBody::Snapshot(_) => "a snapshot",
            CarrierResponseBody::Resource(_) => "a resource",
            CarrierResponseBody::ResourceChunk(_) => "a resource chunk",
            CarrierResponseBody::Resume(_) => "a resume reply",
            CarrierResponseBody::Intent(_) => "an intent result",
            CarrierResponseBody::Opened(_) => "an opened session",
            CarrierResponseBody::RetainedPages(_) => "retained pages",
            CarrierResponseBody::Query(_) => "a query page",
            CarrierResponseBody::QueryV3(_) => "a query fragment",
            CarrierResponseBody::Closed => "a session close",
            CarrierResponseBody::Suspended => "a session suspend",
        }
    )
}

fn misdriven(expected: &str, actual: &Outcome) -> String {
    format!("Graphshell expected {expected} but the session core produced {actual:?}")
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use chirograph::{CarrierError, CarrierNotice, EndpointDescriptor};

    use super::*;

    struct Scripted(VecDeque<Result<CarrierResponseBody, CarrierError>>);

    impl Carrier for Scripted {
        fn request(&mut self, _: CarrierRequestBody) -> Result<CarrierResponseBody, CarrierError> {
            self.0.pop_front().expect("the script ran out")
        }

        fn take_notice(&mut self) -> Option<CarrierNotice> {
            None
        }

        fn wait_for_notice(&mut self) -> Result<CarrierNotice, CarrierError> {
            Err(CarrierError::Disconnected("scripted".into()))
        }

        fn shutdown(&mut self) -> Result<(), CarrierError> {
            Ok(())
        }
    }

    #[test]
    fn a_declined_request_leaves_the_session_free_to_ask_again() {
        let descriptor = EndpointDescriptor {
            label: "scripted".into(),
            projections: Vec::new(),
        };
        let carrier = Scripted(VecDeque::from([
            Ok(CarrierResponseBody::Descriptor(descriptor.clone())),
            Err(CarrierError::Refused("not now".into())),
            Ok(CarrierResponseBody::Descriptor(descriptor)),
        ]));
        let mut session =
            RetainedEndpointSession::over(Box::new(carrier), CapabilityProfile::default())
                .expect("discovery answers");

        let error = session
            .poll_for_change()
            .expect_err("the endpoint declined");
        assert!(error.contains("not now"), "{error}");
        assert_eq!(
            session.poll_for_change(),
            Ok(false),
            "the next poll is asked"
        );
    }
}
