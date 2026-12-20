use std::collections::VecDeque;

use chirograph::{
    CapabilityProfile, CarrierNotice, CarrierOutput, CarrierRequest, CarrierRequestBody,
    CarrierResponseBody, EndpointDescriptor,
};

use crate::core::{Outcome, Progress, SessionCore};

#[derive(Debug)]
#[must_use = "a driver that asked for an item to be sent is waiting on the answer"]
pub enum Advance {
    Send(Vec<u8>),
    Done(Outcome),
    Noted,
}

pub struct SessionDriver {
    core: Option<SessionCore>,
    profile: CapabilityProfile,
    next_id: u64,
    inflight: Option<u64>,
    notices: VecDeque<CarrierNotice>,
}

impl SessionDriver {
    pub fn new(profile: CapabilityProfile) -> Self {
        Self {
            core: None,
            profile,
            next_id: 1,
            inflight: None,
            notices: VecDeque::new(),
        }
    }

    pub fn from_descriptor(descriptor: EndpointDescriptor, profile: CapabilityProfile) -> Self {
        Self {
            core: Some(SessionCore::from_descriptor(descriptor, profile.clone())),
            profile,
            next_id: 1,
            inflight: None,
            notices: VecDeque::new(),
        }
    }

    pub fn core(&self) -> Option<&SessionCore> {
        self.core.as_ref()
    }

    pub fn core_mut(&mut self) -> Option<&mut SessionCore> {
        self.core.as_mut()
    }

    pub fn is_awaiting(&self) -> bool {
        self.inflight.is_some()
    }

    pub fn discover(&mut self) -> Result<Advance, String> {
        match self.core.as_mut() {
            None => self.send(SessionCore::discover_request()),
            Some(core) => {
                let progress = core.rediscover();
                self.begin(progress)
            },
        }
    }

    pub fn begin(&mut self, progress: Progress<Outcome>) -> Result<Advance, String> {
        match progress {
            Progress::Done(outcome) => Ok(Advance::Done(outcome)),
            Progress::Ask(body) => self.send(body).inspect_err(|_| self.abandon()),
            Progress::Refused(message) => Err(message),
        }
    }

    pub fn on_item(&mut self, item: &[u8]) -> Result<Advance, String> {
        let output = chirograph::wire::decode::<CarrierOutput>(item)
            .map_err(|error| format!("endpoint sent an item Graphshell could not read: {error}"))?;
        match output {
            CarrierOutput::Notice(notice) => {
                self.notices.push_back(notice);
                Ok(Advance::Noted)
            },
            CarrierOutput::Response(response) => {
                let expected = self.inflight.ok_or_else(|| {
                    format!(
                        "endpoint answered request {} that Graphshell never sent",
                        response.id
                    )
                })?;
                if response.id != expected {
                    return Err(format!(
                        "endpoint answered request {} while Graphshell was waiting on {expected}",
                        response.id
                    ));
                }
                self.inflight = None;
                let body = match response.body {
                    Ok(body) => body,
                    Err(failure) => {
                        self.abandon();
                        return Err(failure.message);
                    },
                };
                let core = self.core_or_adopt(body)?;
                match core {
                    Adopted::Descriptor(descriptor) => {
                        Ok(Advance::Done(Outcome::Descriptor(Box::new(descriptor))))
                    },
                    Adopted::Folded(progress) => self.begin(progress),
                }
            },
        }
    }

    pub fn take_notice(&mut self) -> Option<CarrierNotice> {
        self.notices.pop_front()
    }

    pub fn queued_notices(&self) -> usize {
        self.notices.len()
    }

    pub fn disconnect(&mut self) {
        self.inflight = None;
        self.notices.clear();
        if let Some(core) = self.core.as_mut() {
            core.disconnect();
        }
    }

    fn abandon(&mut self) {
        if let Some(core) = self.core.as_mut() {
            core.abandon();
        }
    }

    fn send(&mut self, body: CarrierRequestBody) -> Result<Advance, String> {
        if let Some(id) = self.inflight {
            return Err(format!(
                "Graphshell is still waiting on request {id} and will not send another"
            ));
        }
        let id = self.next_id;
        self.next_id += 1;
        let item = chirograph::wire::encode(&CarrierRequest { id, body })
            .map_err(|error| format!("could not encode a Graphshell request: {error}"))?;
        self.inflight = Some(id);
        Ok(Advance::Send(item))
    }

    fn core_or_adopt(&mut self, body: CarrierResponseBody) -> Result<Adopted, String> {
        match self.core.as_mut() {
            Some(core) => Ok(Adopted::Folded(core.on_response(body)?)),
            None => match body {
                CarrierResponseBody::Descriptor(descriptor) => {
                    self.core = Some(SessionCore::from_descriptor(
                        descriptor.clone(),
                        self.profile.clone(),
                    ));
                    Ok(Adopted::Descriptor(descriptor))
                },
                other => Err(crate::session::unexpected("descriptor", &other)),
            },
        }
    }
}

enum Adopted {
    Descriptor(EndpointDescriptor),
    Folded(Progress<Outcome>),
}

pub trait ItemDriven {
    fn take_outgoing(&mut self) -> Vec<Vec<u8>>;
    fn on_item(&mut self, item: &[u8]) -> Result<(), String>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use chirograph::{
        CarrierFailure, CarrierResponse, ProjectionOffer, ProjectionRequest, ProjectionSession,
        ProtocolVersion,
    };
    use sceno::score::{Arrangement, Score};
    use scenotime::{Revision, SceneEpoch};

    fn descriptor() -> EndpointDescriptor {
        let session = ProjectionSession("fixture:one".into());
        EndpointDescriptor {
            label: "fixture endpoint".into(),
            projections: vec![ProjectionOffer {
                label: "one".into(),
                request: ProjectionRequest {
                    version: ProtocolVersion::V1,
                    session,
                    score: Score::new(Arrangement::Spiral(Default::default())),
                },
            }],
        }
    }

    fn driver() -> SessionDriver {
        SessionDriver::from_descriptor(descriptor(), CapabilityProfile::default())
    }

    fn item_of(response: CarrierResponse) -> Vec<u8> {
        chirograph::wire::encode(&CarrierOutput::Response(response)).expect("encodes")
    }

    fn sent(advance: Advance) -> Vec<u8> {
        match advance {
            Advance::Send(item) => item,
            other => panic!("expected an item to send, got {other:?}"),
        }
    }

    fn request_id(item: &[u8]) -> u64 {
        chirograph::wire::decode::<CarrierRequest>(item)
            .expect("a request")
            .id
    }

    fn mount_in_flight(driver: &mut SessionDriver) -> u64 {
        let progress = driver
            .core_mut()
            .expect("discovered")
            .mount(0)
            .expect("offer 0 exists");
        request_id(&sent(driver.begin(progress).expect("mount encodes")))
    }

    #[test]
    fn discovery_builds_the_core() {
        let mut driver = SessionDriver::new(CapabilityProfile::default());
        assert!(driver.core().is_none());
        let item = sent(driver.discover().expect("discovery starts"));
        assert!(driver.is_awaiting());

        let reply = item_of(CarrierResponse {
            id: request_id(&item),
            body: Ok(CarrierResponseBody::Descriptor(descriptor())),
        });
        let advance = driver.on_item(&reply).expect("descriptor is readable");
        assert!(matches!(advance, Advance::Done(Outcome::Descriptor(_))));
        assert!(driver.core().is_some(), "the descriptor built the core");
        assert!(!driver.is_awaiting());
    }

    #[test]
    fn discovering_again_on_a_live_core_is_answered_and_keeps_the_core() {
        let mut driver = driver();
        assert!(driver.core().is_some());
        let item = sent(driver.discover().expect("a second discovery starts"));
        let reply = item_of(CarrierResponse {
            id: request_id(&item),
            body: Ok(CarrierResponseBody::Descriptor(descriptor())),
        });
        let advance = driver
            .on_item(&reply)
            .expect("the descriptor is an answer the core was waiting for");
        assert!(
            matches!(advance, Advance::Done(Outcome::Descriptor(_))),
            "{advance:?}"
        );
        assert!(driver.core().is_some(), "the core survives a rediscovery");
        assert!(!driver.is_awaiting());
    }

    #[test]
    fn an_answer_to_a_request_never_sent_is_refused() {
        let mut driver = driver();
        let stray = item_of(CarrierResponse {
            id: 99,
            body: Ok(CarrierResponseBody::Closed),
        });
        let error = driver.on_item(&stray).expect_err("nothing was in flight");
        assert!(error.contains("never sent"), "{error}");
    }

    #[test]
    fn an_answer_naming_the_wrong_request_is_refused() {
        let mut driver = driver();
        let id = mount_in_flight(&mut driver);
        let stale = item_of(CarrierResponse {
            id: id + 1000,
            body: Ok(CarrierResponseBody::Closed),
        });
        let error = driver.on_item(&stale).expect_err("wrong id");
        assert!(error.contains("while Graphshell was waiting on"), "{error}");
        assert!(driver.is_awaiting(), "the real answer is still expected");
    }

    #[test]
    fn a_refused_second_start_leaves_the_first_answerable() {
        let mut driver = driver();
        let close = driver.core_mut().expect("discovered").close();
        let id = request_id(&sent(driver.begin(close).expect("close encodes")));

        let error = driver.discover().expect_err("one at a time");
        assert!(error.contains("awaiting the endpoint's answer"), "{error}");
        assert!(driver.is_awaiting(), "the close is still in flight");
        assert!(driver.core().expect("core").is_awaiting());

        let reply = item_of(CarrierResponse {
            id,
            body: Ok(CarrierResponseBody::Closed),
        });
        let advance = driver
            .on_item(&reply)
            .expect("the original answer is still accepted");
        assert!(
            matches!(advance, Advance::Done(Outcome::Closed)),
            "{advance:?}"
        );
        assert!(!driver.is_awaiting());
        assert!(!driver.core().expect("core").is_awaiting());
    }

    #[test]
    fn a_second_discovery_before_the_core_exists_is_refused_at_the_send() {
        let mut driver = SessionDriver::new(CapabilityProfile::default());
        let _ = sent(driver.discover().expect("discovery starts"));
        let error = driver.discover().expect_err("one at a time");
        assert!(error.contains("still waiting on request"), "{error}");
    }

    #[test]
    fn a_refusal_clears_the_inflight_request() {
        let mut driver = driver();
        let id = mount_in_flight(&mut driver);
        let refusal = item_of(CarrierResponse {
            id,
            body: Err(CarrierFailure::refused("projection is not available")),
        });
        let error = driver.on_item(&refusal).expect_err("the endpoint said no");
        assert!(error.contains("not available"), "{error}");
        assert!(
            !driver.is_awaiting() && !driver.core().expect("core").is_awaiting(),
            "a refusal is an answer, so the session is free to ask again"
        );
        let _ = mount_in_flight(&mut driver);
    }

    #[test]
    fn a_notice_queues_without_disturbing_the_inflight_request() {
        let mut driver = driver();
        let _ = mount_in_flight(&mut driver);

        let bell = chirograph::wire::encode(&CarrierOutput::Notice(CarrierNotice {
            session: ProjectionSession("fixture:one".into()),
            epoch: SceneEpoch(1),
            revision: Revision(9),
        }))
        .expect("encodes");
        let advance = driver.on_item(&bell).expect("a bell is readable");
        assert!(matches!(advance, Advance::Noted));
        assert_eq!(driver.queued_notices(), 1);
        assert!(
            driver.is_awaiting(),
            "the snapshot answer is still expected"
        );
        assert!(driver.take_notice().is_some());
        assert_eq!(driver.queued_notices(), 0);
    }

    #[test]
    fn an_unreadable_item_is_named_as_such() {
        let mut driver = driver();
        let error = driver.on_item(b"{not cbor").expect_err("garbage");
        assert!(error.contains("could not read"), "{error}");
    }

    #[test]
    fn disconnecting_clears_the_inflight_request() {
        let mut driver = driver();
        let _ = mount_in_flight(&mut driver);
        assert!(driver.is_awaiting());
        driver.disconnect();
        assert!(!driver.is_awaiting());
    }
}
