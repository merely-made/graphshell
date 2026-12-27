use std::fmt::Display;

use chirograph::{
    Carrier, CarrierError, CarrierNotice, CarrierRequest, CarrierRequestBody, CarrierResponseBody,
    ResumeReply, ResumeRequest,
};

use crate::{CompleteEndpoint, ProjectionNoticeSource, dispatch_common};

pub struct LocalCarrier<E, F> {
    endpoint: E,
    resume: F,
    next_id: u64,
}

impl<E, F, R> LocalCarrier<E, F>
where
    E: CompleteEndpoint + ProjectionNoticeSource,
    F: FnMut(&mut E, ResumeRequest) -> Result<ResumeReply, R>,
    R: Into<chirograph::CarrierFailure>,
{
    pub fn new(endpoint: E, resume: F) -> Self {
        Self {
            endpoint,
            resume,
            next_id: 1,
        }
    }

    pub fn endpoint(&self) -> &E {
        &self.endpoint
    }

    pub fn endpoint_mut(&mut self) -> &mut E {
        &mut self.endpoint
    }
}

fn through_the_wire<T>(value: &T) -> Result<T, CarrierError>
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let bytes = chirograph::wire::encode(value).map_err(|error| {
        CarrierError::Disconnected(format!("carrier could not encode a message: {error}"))
    })?;
    chirograph::wire::decode(&bytes).map_err(|error| {
        CarrierError::Disconnected(format!("carrier could not decode a message: {error}"))
    })
}

impl<E, F, R> Carrier for LocalCarrier<E, F>
where
    E: CompleteEndpoint + ProjectionNoticeSource,
    <E as crate::ProjectionSource>::Error: Display,
    <E as crate::PresentationSource>::Error: Display,
    <E as crate::IntentSink>::Error: Display,
    <E as ProjectionNoticeSource>::Error: Display,
    F: FnMut(&mut E, ResumeRequest) -> Result<ResumeReply, R>,
    R: Into<chirograph::CarrierFailure>,
{
    fn request(&mut self, body: CarrierRequestBody) -> Result<CarrierResponseBody, CarrierError> {
        let id = self.next_id;
        self.next_id += 1;
        let request = through_the_wire(&CarrierRequest { id, body })?;
        let response =
            dispatch_common(&mut self.endpoint, request, &mut self.resume).map_err(|plane| {
                CarrierError::Refused(format!(
                    "in-process carrier does not serve the session plane (request {})",
                    plane.id
                ))
            })?;
        let response = through_the_wire(&response)?;
        match response.body {
            Ok(body) => Ok(body),
            Err(failure) => Err(failure.into_error()),
        }
    }

    fn take_notice(&mut self) -> Option<CarrierNotice> {
        self.endpoint.poll_notice().ok().flatten()
    }

    fn wait_for_notice(&mut self) -> Result<CarrierNotice, CarrierError> {
        self.take_notice().ok_or_else(|| {
            CarrierError::Refused("in-process endpoint has no pending notice".to_string())
        })
    }

    fn shutdown(&mut self) -> Result<(), CarrierError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{IntentSink, PresentationSource, ProjectionCatalog, ProjectionSource};
    use chirograph::{
        EndpointDescriptor, IntentInvocation, IntentResult, ProjectionRequest, ProjectionSnapshot,
        ResourceRequest, ResourceResponse,
    };

    #[derive(Default)]
    struct CountingEndpoint {
        describes: std::cell::Cell<usize>,
        notice: Option<CarrierNotice>,
    }

    impl ProjectionCatalog for CountingEndpoint {
        fn describe(&self) -> EndpointDescriptor {
            self.describes.set(self.describes.get() + 1);
            EndpointDescriptor {
                label: "counting".into(),
                projections: Vec::new(),
            }
        }
    }

    impl ProjectionSource for CountingEndpoint {
        type Error = String;
        fn snapshot(&mut self, _: ProjectionRequest) -> Result<ProjectionSnapshot, String> {
            Err("no projections".into())
        }
    }

    impl PresentationSource for CountingEndpoint {
        type Error = String;
        fn resource(&mut self, _: ResourceRequest) -> Result<ResourceResponse, String> {
            Err("no resources".into())
        }
    }

    impl IntentSink for CountingEndpoint {
        type Error = String;
        fn invoke(&mut self, _: IntentInvocation) -> Result<IntentResult, String> {
            Err("no intents".into())
        }
    }

    impl ProjectionNoticeSource for CountingEndpoint {
        type Error = String;
        fn poll_notice(&mut self) -> Result<Option<CarrierNotice>, String> {
            Ok(self.notice.take())
        }
    }

    fn carrier() -> LocalCarrier<
        CountingEndpoint,
        impl FnMut(&mut CountingEndpoint, ResumeRequest) -> Result<ResumeReply, String>,
    > {
        LocalCarrier::new(
            CountingEndpoint::default(),
            |_: &mut CountingEndpoint, _| Err("resume is the endpoint's to answer".to_string()),
        )
    }

    #[test]
    fn a_lapse_on_resume_arrives_as_a_lapse_not_a_refusal() {
        let lapse = chirograph::CarrierError::Lapsed(chirograph::SessionStatus::Expired);
        let mut carrier = LocalCarrier::new(
            CountingEndpoint::default(),
            move |_: &mut CountingEndpoint, _| {
                Err::<ResumeReply, _>(chirograph::CarrierFailure::of(&lapse, false))
            },
        );
        let error = carrier
            .request(CarrierRequestBody::Resume(ResumeRequest {
                session: chirograph::ProjectionSession("counting".into()),
                epoch: chirograph::SceneEpoch(1),
                revision: chirograph::Revision(1),
                engine_revision: None,
            }))
            .unwrap_err();
        assert_eq!(
            error.lapse(),
            Some(chirograph::SessionStatus::Expired),
            "{error}"
        );
    }

    #[test]
    fn a_request_reaches_the_endpoint_and_its_answer_comes_back() {
        let mut carrier = carrier();
        match carrier.request(CarrierRequestBody::Discover).unwrap() {
            CarrierResponseBody::Descriptor(descriptor) => {
                assert_eq!(descriptor.label, "counting");
            },
            other => panic!("expected a descriptor, got {other:?}"),
        }
        assert_eq!(
            carrier.endpoint().describes.get(),
            1,
            "reached exactly once"
        );
    }

    #[test]
    fn an_endpoint_failure_arrives_as_a_failure_not_a_panic() {
        let mut carrier = carrier();
        let error = carrier
            .request(CarrierRequestBody::Resource(ResourceRequest {
                session: chirograph::ProjectionSession("absent".into()),
                resource: chirograph::ContentHash::of(b"absent"),
            }))
            .unwrap_err();
        assert!(error.message().contains("no resources"), "{error}");
        assert!(
            !error.is_disconnected(),
            "an endpoint saying no leaves the session intact"
        );
    }

    #[test]
    fn every_message_survives_the_wire_encoding() {
        let mut carrier = carrier();
        assert!(carrier.request(CarrierRequestBody::Discover).is_ok());

        let notice = CarrierNotice {
            session: chirograph::ProjectionSession("counting".into()),
            epoch: chirograph::SceneEpoch(7),
            revision: chirograph::Revision(3),
        };
        carrier.endpoint_mut().notice = Some(notice.clone());
        assert_eq!(carrier.take_notice(), Some(notice));
        assert_eq!(carrier.take_notice(), None, "a notice is delivered once");
    }

    #[test]
    fn the_session_plane_is_refused_by_name_rather_than_faked() {
        let mut carrier = carrier();
        let error = carrier.request(CarrierRequestBody::Close).unwrap_err();
        assert!(error.message().contains("session plane"), "{error}");
    }

    #[test]
    fn an_endpoint_without_a_dataset_refuses_a_query() {
        let mut carrier = carrier();
        let error = carrier
            .request(CarrierRequestBody::Query(chirograph::QueryRequest::first(
                chirograph::ProjectionSession("counting".into()),
                "ASK {}",
            )))
            .unwrap_err();
        assert!(error.message().contains("holds no dataset"), "{error}");
        assert!(
            !error.is_disconnected(),
            "a refusal leaves the session intact"
        );
    }
}
